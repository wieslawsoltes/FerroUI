//! A producer media frame (video or camera) shared with the ProGPU backend without any CPU copy.
//!
//! Producer storage is wrapped as an external `WGPUTexture` (or dual-plane `NV12`/`P010` luma +
//! chroma pair) on the device. For single-pass zero-copy rendering in `DRAW_IMAGE`,
//! [`ProGpuSharedFrameBitmap::direct_external_binding`] exposes the imported `WGPUTextureView`(s),
//! scene bindings (`PRIMARY` + optional `CHROMA`), orientation UV transform, and precomputed
//! `progpu_native_scene_image_effect` (BT.601/BT.709/BT.2020-PQ, limited/full range, 8-bit NV12 /
//! 10-bit P010 scaling) directly with ZERO intermediate conversion render pass.
//!
//! For callers that explicitly require a single premultiplied `RGBA8Unorm` texture (e.g. 3D
//! `Scene3DFrameSlot` or tiled `ImageBrush`), [`ProGpuSharedFrameBitmap::texture`] lazily converts
//! the external texture once on first use into a pooled `RGBA8Unorm` [`GpuTexture`] and retains
//! the producer's [`FrameLease`] inside a [`GpuCompletion`] until the GPU queue finishes reading
//! (`wgpuQueueOnSubmittedWorkDone`).
//!
//! Because `IBitmapImpl` is `Send + Sync` while `Rc<GpuTexture>` belongs to the render thread,
//! GPU texture slots live in a render-thread table keyed by a monotonic bitmap id; dropping or
//! disposing a bitmap on any thread enqueues its id for retirement on the render thread.

use crate::gpu::{Gpu, GpuTexture};
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::IBitmapImpl;
use ferroui_rendering_contracts::rendering::composition::frames::{
    FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease, FrameRegion, FrameRotation,
    GpuCompletion, GpuTransferReason, HdrMasteringMetadata,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use progpu_native_sys::external_texture::*;
use progpu_native_sys::progpu::{
    progpu_native_affine_2d, progpu_native_scene_external_image_binding,
    progpu_native_scene_image_effect, PROGPU_NATIVE_STATUS_SUCCESS,
};
use progpu_native_sys::webgpu::WGPUTextureView;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread::ThreadId;

static NEXT_FRAME_BITMAP_ID: AtomicU64 = AtomicU64::new(1);
static RETIRED_FRAME_BITMAPS: Mutex<Vec<(ThreadId, u64)>> = Mutex::new(Vec::new());

struct FrameGpuSlot {
    /// External source texture (RGBA/BGRA or NV12/P010 luma plane) until lazily converted.
    source: Option<Rc<GpuTexture>>,
    /// External chroma plane for two-plane NV12/P010 frames until lazily converted.
    chroma: Option<Rc<GpuTexture>>,
    /// Optional platform import owner (e.g. `IMetalExternalTexture`) kept alive until retired.
    owner: Option<Rc<dyn Any>>,
    /// Lazily converted premultiplied `RGBA8Unorm` texture for callers needing a single RGB view.
    converted: Option<Rc<GpuTexture>>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static FRAME_SLOTS: RefCell<HashMap<u64, FrameGpuSlot>> = RefCell::new(HashMap::new());
}

/// Drops render-thread GPU slots for any [`ProGpuSharedFrameBitmap`] instances belonging to the
/// calling thread that were retired from any thread. Must be called on the render thread.
pub(crate) fn release_retired() {
    let current = std::thread::current().id();
    let mine: Vec<u64> = {
        let mut queue = RETIRED_FRAME_BITMAPS.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        queue.retain(|&(owner, id)| {
            if owner == current {
                mine.push(id);
                false
            } else {
                true
            }
        });
        mine
    };
    if mine.is_empty() {
        return;
    }
    let _ = FRAME_SLOTS.try_with(|slots| {
        let mut slots = slots.borrow_mut();
        for id in mine {
            slots.remove(&id);
        }
    });
}

/// Orientation and normalized `[0, 1]^2` UV transform for direct single-pass external sampling.
#[derive(Clone, Copy, Debug)]
pub struct DirectExternalFrameOrientation {
    pub origin_bottom_left: bool,
    pub rotation: FrameRotation,
    pub mirrored: bool,
    pub uv_transform: progpu_native_affine_2d,
}

/// Direct single-pass zero-copy external frame binding returned by
/// [`ProGpuSharedFrameBitmap::direct_external_binding`].
///
/// Callers (such as `drawing_context.rs`'s `DRAW_IMAGE` path) sample [`primary_view`](Self::primary_view)
/// (and [`chroma_view`](Self::chroma_view) for planar `NV12`/`P010`) directly inside the scene
/// pass using [`image_effect`](Self::image_effect) and [`scene_bindings`](Self::scene_bindings)
/// without running any intermediate `frame_conversion` or `nv12_conversion` render pass.
pub struct DirectExternalFrameBinding {
    pub(crate) primary_texture: Rc<GpuTexture>,
    pub(crate) chroma_texture: Option<Rc<GpuTexture>>,
    pub primary_view: WGPUTextureView,
    pub chroma_view: Option<WGPUTextureView>,
    pub width: u32,
    pub height: u32,
    /// Visible crop rectangle in unrotated, top-left-origin source pixels.
    pub visible: FrameRegion,
    pub chroma_width: u32,
    pub chroma_height: u32,
    pub pixel_format: FrameFormat,
    pub color_space: FrameColor,
    pub hdr_max_nits: f32,
    pub hdr_max_fall_nits: f32,
    pub orientation: DirectExternalFrameOrientation,
    pub opaque: bool,
    pub premultiplied: bool,
    /// True when the primary view is already top-left sRGB RGBA8/BGRA8 and can be sampled
    /// straight through with no shader color/YUV/orientation conversion pass.
    pub is_direct_passthrough_rgb: bool,
    /// True when this binding carries dual-plane `NV12`/`P010` (`PRIMARY` + `CHROMA`) sampled in
    /// one pass by `ImageEffect.wgsl` without any intermediate `nv12_conversion` pass.
    pub is_direct_planar_yuv: bool,
    /// Precomputed `progpu_native_scene_image_effect` from ProGPU's native external-texture ABI.
    pub image_effect: progpu_native_scene_image_effect,
    /// Scene external-image bindings ordered `(PRIMARY [, CHROMA])`.
    pub scene_bindings: Vec<progpu_native_scene_external_image_binding>,
    /// Retained producer lease that the caller must attach to GPU queue completion if not converted.
    pub lease: Option<FrameLease>,
    /// Optional native platform import owner retained alongside `primary_texture`/`chroma_texture`.
    pub owner: Option<Rc<dyn Any>>,
}

impl DirectExternalFrameBinding {
    /// Live `WGPUTextureView` borrowed from the retained primary GPU texture.
    pub fn live_primary_view(&self) -> WGPUTextureView {
        self.primary_texture.view()
    }

    /// Live `WGPUTextureView` borrowed from the retained chroma GPU texture, if planar.
    pub fn live_chroma_view(&self) -> Option<WGPUTextureView> {
        self.chroma_texture.as_ref().map(|tex| tex.view())
    }

    /// Content version of the retained primary GPU texture.
    pub fn primary_version(&self) -> u64 {
        self.primary_texture.version()
    }

    /// Content version of the retained chroma GPU texture, if planar.
    pub fn chroma_version(&self) -> Option<u64> {
        self.chroma_texture.as_ref().map(|tex| tex.version())
    }
}

const fn rotation_to_quarter_turns(rotation: FrameRotation) -> u8 {
    match rotation {
        FrameRotation::None => 0,
        FrameRotation::Clockwise90 => 1,
        FrameRotation::Clockwise180 => 2,
        FrameRotation::Clockwise270 => 3,
    }
}

pub(crate) const fn orient_packed(rotation: FrameRotation, mirrored: bool) -> u32 {
    (rotation_to_quarter_turns(rotation) as u32) | ((mirrored as u32) << 2)
}

pub(crate) const fn effective_visible(
    visible: FrameRegion,
    width: u32,
    height: u32,
) -> FrameRegion {
    if visible.width == 0 || visible.height == 0 || visible.x >= width || visible.y >= height {
        FrameRegion { x: 0, y: 0, width, height }
    } else {
        let max_w = width - visible.x;
        let max_h = height - visible.y;
        FrameRegion {
            x: visible.x,
            y: visible.y,
            width: if visible.width < max_w { visible.width } else { max_w },
            height: if visible.height < max_h { visible.height } else { max_h },
        }
    }
}

pub(crate) const fn oriented_size(visible: FrameRegion, rotation: FrameRotation) -> (u32, u32) {
    match rotation {
        FrameRotation::Clockwise90 | FrameRotation::Clockwise270 => (visible.height, visible.width),
        FrameRotation::None | FrameRotation::Clockwise180 => (visible.width, visible.height),
    }
}

const fn format_to_native_external(format: FrameFormat) -> u32 {
    match format {
        FrameFormat::Rgba8 => PROGPU_NATIVE_EXTERNAL_FORMAT_RGBA8,
        FrameFormat::Bgra8 => PROGPU_NATIVE_EXTERNAL_FORMAT_BGRA8,
        FrameFormat::Nv12 => PROGPU_NATIVE_EXTERNAL_FORMAT_NV12,
        FrameFormat::P010 => PROGPU_NATIVE_EXTERNAL_FORMAT_P010,
    }
}

const fn color_to_native_external(color: FrameColor) -> u32 {
    match color {
        FrameColor::Srgb | FrameColor::Unsupported => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_SRGB,
        FrameColor::Rec709Limited => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT709_LIMITED,
        FrameColor::Rec709Full => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT709_FULL,
        FrameColor::Bt2020PqLimited => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT2020_PQ_LIMITED,
        FrameColor::Bt2020PqFull => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT2020_PQ_FULL,
    }
}

/// Builds `(image_effect, uv_transform, scene_bindings)` through ProGPU's canonical C ABI
/// (`progpu_native_external_texture_*`) using an empty hook table so view refcounts are untouched.
fn build_native_external_metadata(
    resource_id: u64,
    generation: u64,
    format: FrameFormat,
    color: FrameColor,
    alpha: FrameAlpha,
    width: u32,
    height: u32,
    bottom_up: bool,
    rotation: FrameRotation,
    mirrored: bool,
    hdr_mastering: Option<HdrMasteringMetadata>,
    primary_view: WGPUTextureView,
    chroma_view: Option<WGPUTextureView>,
) -> Option<(
    progpu_native_scene_image_effect,
    progpu_native_affine_2d,
    Vec<progpu_native_scene_external_image_binding>,
)> {
    let mut flags = PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_IS_INITIALIZED;
    if alpha != FrameAlpha::Straight {
        flags |= PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_PREMULTIPLIED_ALPHA;
    }
    if bottom_up {
        flags |= PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_ORIGIN_BOTTOM_LEFT;
    }
    if mirrored {
        flags |= PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_FLIP_X;
    }
    let (max_cll, max_fall) = hdr_mastering
        .filter(|m| m.is_valid())
        .map_or((0.0, 0.0), |m| (m.max_cll_nits, m.max_fall_nits));

    let desc = progpu_native_external_texture_desc {
        handle_kind: PROGPU_NATIVE_EXTERNAL_TEXTURE_SAME_DEVICE_VIEW,
        pixel_format: format_to_native_external(format),
        color_space: color_to_native_external(color),
        width,
        height,
        plane_count: if chroma_view.is_some() { 2 } else { 1 },
        flags,
        resource_id: resource_id.max(1),
        generation: generation.max(1),
        primary_handle: primary_view as usize,
        secondary_handle: chroma_view.map_or(0, |v| v as usize),
        origin_bottom_left: u8::from(bottom_up),
        rotation_quarter_turns: rotation_to_quarter_turns(rotation),
        flip_x: u8::from(mirrored),
        flip_y: 0,
        hdr_max_luminance_nits: max_cll,
        hdr_max_fall_nits: max_fall,
        ..progpu_native_external_texture_desc::default()
    };

    // Pass an explicit empty hook table so no process-wide default hooks can mutate view refcounts.
    let empty_hooks = progpu_native_external_texture_platform_hooks::default();
    let mut native_lease: *mut progpu_native_external_texture_lease = ptr::null_mut();
    // SAFETY: `desc` and `empty_hooks` are initialized C ABI structs borrowed for the call;
    // `engine` is null and `empty_hooks` has null release hooks, so releasing `native_lease`
    // frees only its C++ metadata struct without touching `primary_view`/`chroma_view`.
    unsafe {
        if progpu_native_external_texture_import_with_hooks(
            ptr::null_mut(),
            &desc,
            &empty_hooks,
            &mut native_lease,
        ) != PROGPU_NATIVE_STATUS_SUCCESS
            || native_lease.is_null()
        {
            return None;
        }
        let mut effect: progpu_native_scene_image_effect = std::mem::zeroed();
        let mut uv_transform: progpu_native_affine_2d = std::mem::zeroed();
        let mut raw_bindings: [progpu_native_scene_external_image_binding; 2] = std::mem::zeroed();
        let mut binding_count: usize = 0;

        let ok_effect = progpu_native_external_texture_fill_image_effect(native_lease, &mut effect)
            == PROGPU_NATIVE_STATUS_SUCCESS;
        let ok_uv = progpu_native_external_texture_fill_uv_transform(native_lease, &mut uv_transform)
            == PROGPU_NATIVE_STATUS_SUCCESS;
        let ok_bindings = progpu_native_external_texture_get_scene_bindings(
            native_lease,
            raw_bindings.as_mut_ptr(),
            raw_bindings.len(),
            &mut binding_count,
        ) == PROGPU_NATIVE_STATUS_SUCCESS;

        progpu_native_external_texture_release(native_lease);

        if !ok_effect || !ok_uv || !ok_bindings {
            return None;
        }
        let count = binding_count.min(raw_bindings.len());
        Some((effect, uv_transform, raw_bindings[..count].to_vec()))
    }
}

/// A shared GPU media frame (or timeline-semaphore snapshot) rendered natively by ProGPU.
pub struct ProGpuSharedFrameBitmap {
    id: u64,
    owner_thread: ThreadId,
    retired: AtomicBool,
    device_id: u64,
    pixel_size: PixelSize,
    visible: FrameRegion,
    format: FrameFormat,
    color: FrameColor,
    alpha: FrameAlpha,
    rotation: FrameRotation,
    mirrored: bool,
    hdr_mastering: Option<HdrMasteringMetadata>,
    rec709: bool,
    bottom_up: bool,
    opaque: bool,
    limited_range: bool,
    conversion: GpuTransferReason,
    /// Producer lease held until GPU reads retire via `GpuCompletion`. `None` once converted,
    /// disposed, or for pre-converted snapshots.
    frame: Mutex<Option<FrameLease>>,
}

impl ProGpuSharedFrameBitmap {
    /// Creates a shared frame bitmap backed by a single-plane external texture (`BGRA8` or `RGBA8`).
    /// Must be called on the render thread owning `source`.
    pub(crate) fn new(
        source: Rc<GpuTexture>,
        owner: Option<Rc<dyn Any>>,
        frame: FrameLease,
    ) -> Self {
        release_retired();
        let metadata = frame.metadata();
        let rec709 = matches!(metadata.color, FrameColor::Rec709Full | FrameColor::Rec709Limited);
        let limited_range = matches!(
            metadata.color,
            FrameColor::Rec709Limited | FrameColor::Bt2020PqLimited
        );
        let conversion = if rec709
            || matches!(
                metadata.color,
                FrameColor::Bt2020PqLimited | FrameColor::Bt2020PqFull
            ) {
            GpuTransferReason::ColorSpaceConversion
        } else if metadata.format != FrameFormat::Rgba8 || !metadata.top_left_origin {
            GpuTransferReason::PixelFormatConversion
        } else {
            GpuTransferReason::DeviceCompatibility
        };
        let id = NEXT_FRAME_BITMAP_ID.fetch_add(1, Ordering::Relaxed);
        let device_id = source.device().id();
        let visible = effective_visible(metadata.visible, metadata.width, metadata.height);
        let (out_w, out_h) = oriented_size(visible, metadata.rotation);
        let pixel_size = PixelSize::new(out_w as i32, out_h as i32);
        let bottom_up = !metadata.top_left_origin;
        let opaque = metadata.alpha == FrameAlpha::Opaque;
        let format = metadata.format;
        let color = metadata.color;
        let alpha = metadata.alpha;
        let rotation = metadata.rotation;
        let mirrored = metadata.mirrored;
        FRAME_SLOTS.with(|slots| {
            slots.borrow_mut().insert(
                id,
                FrameGpuSlot {
                    source: Some(source),
                    chroma: None,
                    owner,
                    converted: None,
                },
            );
        });
        Self {
            id,
            owner_thread: std::thread::current().id(),
            retired: AtomicBool::new(false),
            device_id,
            pixel_size,
            visible,
            format,
            color,
            alpha,
            rotation,
            mirrored,
            hdr_mastering: None,
            rec709,
            bottom_up,
            opaque,
            limited_range,
            conversion,
            frame: Mutex::new(Some(frame)),
        }
    }

    /// Creates a shared frame bitmap backed by two NV12 external textures (`luma` `R8Unorm` and
    /// `chroma` `RG8Unorm`). Must be called on the render thread owning both textures.
    #[allow(dead_code)]
    pub(crate) fn new_nv12(
        luma: Rc<GpuTexture>,
        chroma: Rc<GpuTexture>,
        owner: Option<Rc<dyn Any>>,
        frame: FrameLease,
    ) -> Self {
        Self::new_planar(luma, chroma, owner, frame, None)
    }

    /// Creates a shared frame bitmap backed by two P010 HDR10 external textures (`luma` `R16Unorm`
    /// and `chroma` `RG16Unorm`) with optional static HDR10 mastering metadata (`MaxCLL`/`MaxFALL`).
    #[allow(dead_code)]
    pub(crate) fn new_p010(
        luma: Rc<GpuTexture>,
        chroma: Rc<GpuTexture>,
        owner: Option<Rc<dyn Any>>,
        frame: FrameLease,
        hdr_mastering: Option<HdrMasteringMetadata>,
    ) -> Self {
        Self::new_planar(luma, chroma, owner, frame, hdr_mastering)
    }

    fn new_planar(
        luma: Rc<GpuTexture>,
        chroma: Rc<GpuTexture>,
        owner: Option<Rc<dyn Any>>,
        frame: FrameLease,
        hdr_mastering: Option<HdrMasteringMetadata>,
    ) -> Self {
        release_retired();
        let metadata = frame.metadata();
        let id = NEXT_FRAME_BITMAP_ID.fetch_add(1, Ordering::Relaxed);
        let device_id = luma.device().id();
        let visible = effective_visible(metadata.visible, metadata.width, metadata.height);
        let (out_w, out_h) = oriented_size(visible, metadata.rotation);
        let pixel_size = PixelSize::new(out_w as i32, out_h as i32);
        let bottom_up = !metadata.top_left_origin;
        let limited_range = matches!(
            metadata.color,
            FrameColor::Rec709Limited | FrameColor::Bt2020PqLimited
        );
        let format = metadata.format;
        let color = metadata.color;
        let alpha = metadata.alpha;
        let rotation = metadata.rotation;
        let mirrored = metadata.mirrored;
        let is_hdr = matches!(color, FrameColor::Bt2020PqLimited | FrameColor::Bt2020PqFull);
        FRAME_SLOTS.with(|slots| {
            slots.borrow_mut().insert(
                id,
                FrameGpuSlot {
                    source: Some(luma),
                    chroma: Some(chroma),
                    owner,
                    converted: None,
                },
            );
        });
        Self {
            id,
            owner_thread: std::thread::current().id(),
            retired: AtomicBool::new(false),
            device_id,
            pixel_size,
            visible,
            format,
            color,
            alpha,
            rotation,
            mirrored,
            hdr_mastering,
            rec709: !is_hdr,
            bottom_up,
            opaque: true,
            limited_range,
            conversion: GpuTransferReason::PixelFormatConversion,
            frame: Mutex::new(Some(frame)),
        }
    }

    /// Creates a frame bitmap backed by an already-converted premultiplied `RGBA8Unorm` texture
    /// (for timeline-semaphore snapshots or browser `copyExternalImageToTexture` uploads).
    #[allow(dead_code)]
    pub(crate) fn new_converted(texture: Rc<GpuTexture>, pixel_size: PixelSize, opaque: bool) -> Self {
        release_retired();
        let id = NEXT_FRAME_BITMAP_ID.fetch_add(1, Ordering::Relaxed);
        let device_id = texture.device().id();
        FRAME_SLOTS.with(|slots| {
            slots.borrow_mut().insert(
                id,
                FrameGpuSlot {
                    source: None,
                    chroma: None,
                    owner: None,
                    converted: Some(texture),
                },
            );
        });
        Self {
            id,
            owner_thread: std::thread::current().id(),
            retired: AtomicBool::new(false),
            device_id,
            pixel_size,
            visible: FrameRegion {
                x: 0,
                y: 0,
                width: pixel_size.width.max(0) as u32,
                height: pixel_size.height.max(0) as u32,
            },
            format: FrameFormat::Rgba8,
            color: FrameColor::Srgb,
            alpha: if opaque {
                FrameAlpha::Opaque
            } else {
                FrameAlpha::Premultiplied
            },
            rotation: FrameRotation::None,
            mirrored: false,
            hdr_mastering: None,
            rec709: false,
            bottom_up: false,
            opaque,
            limited_range: false,
            conversion: GpuTransferReason::DeviceCompatibility,
            frame: Mutex::new(None),
        }
    }

    /// Attaches static HDR10 mastering luminance metadata (`MaxCLL` / `MaxFALL`) to this frame.
    #[allow(dead_code)]
    pub(crate) fn with_hdr_mastering(mut self, mastering: HdrMasteringMetadata) -> Self {
        if mastering.is_valid() {
            self.hdr_mastering = Some(mastering);
        }
        self
    }

    /// Identifier of the owning [`crate::ProGpuDevice`].
    pub(crate) fn device_id(&self) -> u64 {
        self.device_id
    }

    /// Pixel format of the imported external media frame.
    #[allow(dead_code)]
    pub(crate) fn format(&self) -> FrameFormat {
        self.format
    }

    /// Color space / transfer metadata of the imported external media frame.
    #[allow(dead_code)]
    pub(crate) fn color(&self) -> FrameColor {
        self.color
    }

    /// Whether the frame texture is known opaque.
    pub(crate) fn is_opaque(&self) -> bool {
        self.opaque
    }

    /// Whether a lazy converted `RGBA8Unorm` texture has already been materialized.
    #[cfg(test)]
    pub(crate) fn has_converted_texture(&self) -> bool {
        FRAME_SLOTS
            .try_with(|slots| {
                slots
                    .borrow()
                    .get(&self.id)
                    .is_some_and(|slot| slot.converted.is_some())
            })
            .unwrap_or(false)
    }

    /// Returns a direct single-pass zero-copy external frame binding when this frame can be
    /// sampled directly inside `DRAW_IMAGE` without running an intermediate `frame_conversion` or
    /// `nv12_conversion` GPU pass:
    /// - Top-left (or UV-transformed) sRGB `RGBA8`/`BGRA8` (`is_direct_passthrough_rgb = true`
    ///   when top-left, unrotated, unmirrored, uncropped), OR
    /// - Dual-plane `NV12` / `P010` (`PRIMARY` luma + `CHROMA` UV) with precomputed
    ///   `progpu_native_scene_image_effect` (`is_direct_planar_yuv = true`), OR
    /// - Already-converted `RGBA8Unorm` snapshot (`new_converted`).
    ///
    /// Returns `None` for single-plane `Rec709Full`/`Rec709Limited` RGB frames requiring the
    /// BT.1886 transfer pass (so callers fall back to [`texture`](Self::texture)), or when the
    /// frame/device is retired or lost. Never materializes `slot.converted`.
    pub fn direct_external_binding(&self) -> Option<DirectExternalFrameBinding> {
        release_retired();
        if self.retired.load(Ordering::Acquire) {
            return None;
        }
        let lease = {
            let guard = self.frame.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(frame) = guard.as_ref() {
                if !frame.is_current() {
                    return None;
                }
                Some(frame.clone())
            } else {
                None
            }
        };

        FRAME_SLOTS
            .try_with(|slots| {
                let slots = slots.borrow();
                let slot = slots.get(&self.id)?;

                // Pre-converted snapshot (or already-converted fallback): direct sRGB passthrough.
                if slot.source.is_none() {
                    let converted = slot.converted.clone()?;
                    if converted.device().is_lost() {
                        return None;
                    }
                    let width = converted.width();
                    let height = converted.height();
                    let primary_view = converted.view();
                    let resource_id = converted.id() | (1u64 << 62);
                    let generation = converted.version().max(1);
                    let (image_effect, uv_transform, scene_bindings) =
                        build_native_external_metadata(
                            resource_id,
                            generation,
                            FrameFormat::Rgba8,
                            FrameColor::Srgb,
                            self.alpha,
                            width,
                            height,
                            false,
                            FrameRotation::None,
                            false,
                            None,
                            primary_view,
                            None,
                        )?;
                    return Some(DirectExternalFrameBinding {
                        primary_texture: converted,
                        chroma_texture: None,
                        primary_view,
                        chroma_view: None,
                        width,
                        height,
                        visible: FrameRegion { x: 0, y: 0, width, height },
                        chroma_width: 0,
                        chroma_height: 0,
                        pixel_format: FrameFormat::Rgba8,
                        color_space: FrameColor::Srgb,
                        hdr_max_nits: 0.0,
                        hdr_max_fall_nits: 0.0,
                        orientation: DirectExternalFrameOrientation {
                            origin_bottom_left: false,
                            rotation: FrameRotation::None,
                            mirrored: false,
                            uv_transform,
                        },
                        opaque: self.opaque,
                        premultiplied: self.alpha != FrameAlpha::Straight,
                        is_direct_passthrough_rgb: true,
                        is_direct_planar_yuv: false,
                        image_effect,
                        scene_bindings,
                        lease: None,
                        owner: None,
                    });
                }

                let primary = slot.source.clone()?;
                if primary.device().is_lost() {
                    return None;
                }
                let chroma = slot.chroma.clone();
                let is_planar =
                    matches!(self.format, FrameFormat::Nv12 | FrameFormat::P010) && chroma.is_some();

                if !is_planar {
                    // Single-plane RGB direct passthrough requires sRGB color space (no BT.1886
                    // transfer shader needed) and non-straight alpha.
                    if !matches!(self.format, FrameFormat::Rgba8 | FrameFormat::Bgra8)
                        || self.color != FrameColor::Srgb
                        || self.alpha == FrameAlpha::Straight
                    {
                        return None;
                    }
                } else if self.color == FrameColor::Srgb || self.color == FrameColor::Unsupported {
                    return None;
                }

                let width = primary.width();
                let height = primary.height();
                let visible = effective_visible(self.visible, width, height);
                let (chroma_width, chroma_height) = chroma
                    .as_ref()
                    .map_or((0, 0), |c| (c.width(), c.height()));
                let primary_view = primary.view();
                let chroma_view = chroma.as_ref().map(|c| c.view());
                let resource_id = primary.id() | (1u64 << 62);
                let generation = primary.version().max(1);

                let (image_effect, uv_transform, scene_bindings) = build_native_external_metadata(
                    resource_id,
                    generation,
                    self.format,
                    self.color,
                    self.alpha,
                    width,
                    height,
                    self.bottom_up,
                    self.rotation,
                    self.mirrored,
                    self.hdr_mastering,
                    primary_view,
                    chroma_view,
                )?;

                let uncropped = visible.x == 0
                    && visible.y == 0
                    && visible.width == width
                    && visible.height == height;
                let is_direct_passthrough_rgb = !is_planar
                    && !self.bottom_up
                    && self.rotation == FrameRotation::None
                    && !self.mirrored
                    && uncropped;

                Some(DirectExternalFrameBinding {
                    primary_texture: primary,
                    chroma_texture: chroma,
                    primary_view,
                    chroma_view,
                    width,
                    height,
                    visible,
                    chroma_width,
                    chroma_height,
                    pixel_format: self.format,
                    color_space: self.color,
                    hdr_max_nits: image_effect.yuv_red[3],
                    hdr_max_fall_nits: image_effect.yuv_green[3],
                    orientation: DirectExternalFrameOrientation {
                        origin_bottom_left: self.bottom_up,
                        rotation: self.rotation,
                        mirrored: self.mirrored,
                        uv_transform,
                    },
                    opaque: self.opaque,
                    premultiplied: self.alpha != FrameAlpha::Straight,
                    is_direct_passthrough_rgb,
                    is_direct_planar_yuv: is_planar,
                    image_effect,
                    scene_bindings,
                    lease,
                    owner: slot.owner.clone(),
                })
            })
            .ok()
            .flatten()
    }

    /// Returns the premultiplied `RGBA8Unorm` texture for this frame on `gpu`, performing the
    /// single GPU conversion pass lazily on first call and scheduling non-blocking lease retirement.
    ///
    /// Prefer [`direct_external_binding`](Self::direct_external_binding) on 2D `DRAW_IMAGE` paths
    /// to eliminate the intermediate conversion pass completely; this method remains for callers
    /// that require a single `RGBA8Unorm` texture (e.g. `Scene3DFrameSlot` or tiled `ImageBrush`).
    pub(crate) fn texture(&self, gpu: &Gpu) -> Option<Rc<GpuTexture>> {
        release_retired();
        if gpu.device().id() != self.device_id || gpu.device().is_lost() {
            return None;
        }
        FRAME_SLOTS
            .try_with(|slots| {
                let mut slots = slots.borrow_mut();
                let slot = slots.get_mut(&self.id)?;
                if let Some(converted) = &slot.converted {
                    return Some(converted.clone());
                }
                let mut lease_guard = self.frame.lock().unwrap_or_else(|e| e.into_inner());
                let frame = lease_guard.clone()?;
                if !frame.is_current() {
                    return None;
                }
                let source = slot.source.clone()?;
                let visible = effective_visible(self.visible, source.width(), source.height());
                let (out_w, out_h) = oriented_size(visible, self.rotation);
                let vis = [
                    visible.x as f32,
                    visible.y as f32,
                    visible.width as f32,
                    visible.height as f32,
                ];
                let orient = orient_packed(self.rotation, self.mirrored);
                let converted = match (&slot.chroma, self.format) {
                    (Some(chroma), FrameFormat::P010) => {
                        let is_bt2020_pq = matches!(
                            self.color,
                            FrameColor::Bt2020PqLimited | FrameColor::Bt2020PqFull
                        );
                        let max_cll = self
                            .hdr_mastering
                            .filter(|m| m.is_valid())
                            .map_or(0.0, |m| m.max_cll_nits);
                        gpu.convert_p010_texture_oriented(
                            &source,
                            chroma,
                            out_w,
                            out_h,
                            vis,
                            self.limited_range,
                            is_bt2020_pq,
                            self.bottom_up,
                            orient,
                            max_cll,
                        )?
                    }
                    (Some(chroma), _) => gpu.convert_nv12_texture_oriented(
                        &source,
                        chroma,
                        out_w,
                        out_h,
                        vis,
                        self.limited_range,
                        self.bottom_up,
                        orient,
                    )?,
                    (None, _) => gpu.convert_frame_texture_oriented(
                        &source,
                        out_w,
                        out_h,
                        vis,
                        self.rec709,
                        self.bottom_up,
                        self.opaque,
                        orient,
                    )?,
                };
                frame.counters().gpu_conversion(self.conversion);
                let completion = GpuCompletion::new();
                if completion.retain(frame).is_err() {
                    completion.mark_indeterminate();
                }
                gpu.device().release_frames_after_submitted_work(completion);
                *lease_guard = None;
                slot.source = None;
                slot.chroma = None;
                slot.owner = None;
                slot.converted = Some(converted.clone());
                Some(converted)
            })
            .ok()
            .flatten()
    }

    fn retire(&self) {
        *self.frame.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if !self.retired.swap(true, Ordering::AcqRel) {
            RETIRED_FRAME_BITMAPS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((self.owner_thread, self.id));
        }
    }
}

impl Drop for ProGpuSharedFrameBitmap {
    fn drop(&mut self) {
        self.retire();
    }
}

impl IBitmapImpl for ProGpuSharedFrameBitmap {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(&self, _: &mut dyn Write, _: &BitmapEncoderOptions) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "GPU frame export requires an explicit counted capture ({})",
                FrameError::CpuTransferForbidden
            ),
        ))
    }

    fn dispose(&self) {
        self.retire();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::ProGpuDevice;
    use ferroui_rendering_contracts::rendering::composition::frames::{
        FrameBudget, FrameBudgetLimits, FrameIdentity, FrameMetadata, FramePlane, FrameRegion,
    };
    use progpu_native_sys::progpu::{
        PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_CHROMA, PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY,
    };
    use progpu_native_sys::webgpu::{
        WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_R16Unorm, WGPUTextureFormat_R8Unorm,
        WGPUTextureFormat_RG16Unorm, WGPUTextureFormat_RG8Unorm, WGPUTextureFormat_RGBA8Unorm,
    };
    use std::time::Duration;

    fn make_meta(
        width: u32,
        height: u32,
        format: FrameFormat,
        color: FrameColor,
        top_left_origin: bool,
    ) -> FrameMetadata {
        let (planes, retained_bytes) = match format {
            FrameFormat::Rgba8 | FrameFormat::Bgra8 => {
                let len = u64::from(width) * u64::from(height) * 4;
                (vec![FramePlane { offset: 0, stride: u64::from(width) * 4, length: len }], len)
            }
            FrameFormat::Nv12 => {
                let y = u64::from(width) * u64::from(height);
                let uv = y / 2;
                (
                    vec![
                        FramePlane { offset: 0, stride: u64::from(width), length: y },
                        FramePlane { offset: y, stride: u64::from(width), length: uv },
                    ],
                    y + uv,
                )
            }
            FrameFormat::P010 => {
                let y = u64::from(width) * u64::from(height) * 2;
                let uv = y / 2;
                (
                    vec![
                        FramePlane { offset: 0, stride: u64::from(width) * 2, length: y },
                        FramePlane { offset: y, stride: u64::from(width) * 2, length: uv },
                    ],
                    y + uv,
                )
            }
        };
        FrameMetadata {
            identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format,
            color,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 1,
            planes,
            retained_bytes,
        }
    }

    #[test]
    fn direct_external_binding_skips_conversion_pass_for_srgb_rgb_and_dual_plane_nv12_p010() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let budget = FrameBudget::new(FrameBudgetLimits::default());

        // 1. Top-left sRGB BGRA8 & RGBA8 -> direct passthrough with zero conversion pass
        for (format, wgpu_fmt) in [
            (FrameFormat::Rgba8, WGPUTextureFormat_RGBA8Unorm),
            (FrameFormat::Bgra8, WGPUTextureFormat_BGRA8Unorm),
        ] {
            let tex = GpuTexture::new_with_format(gpu.device(), 16, 16, wgpu_fmt);
            let lease = budget
                .lease(make_meta(16, 16, format, FrameColor::Srgb, true), ())
                .unwrap();
            let counters = lease.counters();
            let bitmap = ProGpuSharedFrameBitmap::new(tex.clone(), None, lease);

            let binding = bitmap
                .direct_external_binding()
                .expect("top-left sRGB RGB must admit direct zero-copy binding");
            assert!(binding.is_direct_passthrough_rgb);
            assert!(!binding.is_direct_planar_yuv);
            assert_eq!(binding.primary_view, tex.view());
            assert!(binding.chroma_view.is_none());
            assert_eq!(binding.scene_bindings.len(), 1);
            assert_eq!(binding.scene_bindings[0].flags, PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY);
            assert_eq!(binding.image_effect.flags0[0], 0.0);
            assert_eq!(binding.image_effect.flags0[1], 0.0);
            assert!(!bitmap.has_converted_texture(), "converted texture must stay lazy");
            assert_eq!(counters.snapshot().gpu_conversions, 0);
            assert_eq!(counters.snapshot().preview.attempts, 0);
        }

        // 2. Single-plane Rec709Full RGB requires BT.1886 transfer -> falls back to lazy texture()
        {
            let tex = GpuTexture::new_with_format(gpu.device(), 16, 16, WGPUTextureFormat_RGBA8Unorm);
            let lease = budget
                .lease(make_meta(16, 16, FrameFormat::Rgba8, FrameColor::Rec709Full, true), ())
                .unwrap();
            let bitmap = ProGpuSharedFrameBitmap::new(tex, None, lease);
            assert!(
                bitmap.direct_external_binding().is_none(),
                "single-plane Rec709Full must fall back to BT.1886 conversion"
            );
            assert!(!bitmap.has_converted_texture());
        }

        // 3. Dual-plane NV12 (R8 + RG8, Rec709Limited) -> direct single-pass planar YUV binding
        {
            let luma = GpuTexture::new_with_format(gpu.device(), 32, 16, WGPUTextureFormat_R8Unorm);
            let chroma = GpuTexture::new_with_format(gpu.device(), 16, 8, WGPUTextureFormat_RG8Unorm);
            let lease = budget
                .lease(make_meta(32, 16, FrameFormat::Nv12, FrameColor::Rec709Limited, true), ())
                .unwrap();
            let counters = lease.counters();
            let bitmap = ProGpuSharedFrameBitmap::new_nv12(luma.clone(), chroma.clone(), None, lease);

            let binding = bitmap
                .direct_external_binding()
                .expect("NV12 must admit direct dual-plane binding");
            assert!(!binding.is_direct_passthrough_rgb);
            assert!(binding.is_direct_planar_yuv);
            assert_eq!(binding.primary_view, luma.view());
            assert_eq!(binding.chroma_view, Some(chroma.view()));
            assert_eq!(binding.chroma_width, 16);
            assert_eq!(binding.chroma_height, 8);
            assert_eq!(binding.scene_bindings.len(), 2);
            assert_eq!(binding.scene_bindings[0].flags, PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_PRIMARY);
            assert_eq!(binding.scene_bindings[1].flags, PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE_CHROMA);
            assert_eq!(binding.image_effect.flags0[0], 1.0, "planar YUV flag");
            assert_eq!(binding.image_effect.flags0[1], 0.0, "flags0[1] reserved for mask");
            assert!((binding.image_effect.yuv_range[0] - 16.0 / 255.0).abs() < 1e-5);
            assert!((binding.image_effect.yuv_red[2] - 1.5748).abs() < 1e-4, "BT.709 Cr->R");
            assert!(!bitmap.has_converted_texture(), "NV12 must not run intermediate nv12_conversion");
            assert_eq!(counters.snapshot().gpu_conversions, 0);
        }

        // 4. Dual-plane P010 HDR10 (R16Unorm + RG16Unorm, Bt2020PqLimited) -> direct single-pass PQ binding
        {
            let luma = GpuTexture::new_with_format(gpu.device(), 32, 16, WGPUTextureFormat_R16Unorm);
            let chroma = GpuTexture::new_with_format(gpu.device(), 16, 8, WGPUTextureFormat_RG16Unorm);
            let lease = budget
                .lease(make_meta(32, 16, FrameFormat::P010, FrameColor::Bt2020PqLimited, true), ())
                .unwrap();
            let counters = lease.counters();
            let mastering = HdrMasteringMetadata { max_cll_nits: 1000.0, max_fall_nits: 400.0 };
            let bitmap = ProGpuSharedFrameBitmap::new_p010(
                luma.clone(),
                chroma.clone(),
                None,
                lease,
                Some(mastering),
            );

            let binding = bitmap
                .direct_external_binding()
                .expect("P010 HDR10 must admit direct dual-plane PQ binding");
            assert!(!binding.is_direct_passthrough_rgb);
            assert!(binding.is_direct_planar_yuv);
            assert_eq!(binding.pixel_format, FrameFormat::P010);
            assert_eq!(binding.color_space, FrameColor::Bt2020PqLimited);
            assert_eq!(binding.scene_bindings.len(), 2);
            assert_eq!(binding.image_effect.flags0[0], 1.0, "planar YUV flag");
            assert_eq!(
                binding.image_effect.flags0[1], 0.0,
                "flags0[1] is reserved for requires_effect_mask (PQ travels in yuv_blue[3])"
            );
            assert_ne!(
                (binding.image_effect.yuv_blue[3] as u32) & (1u32 << 5),
                0,
                "ST.2084 PQ HDR flag must be set in yuv_blue[3] bit 5"
            );
            assert!((binding.hdr_max_nits - 1000.0).abs() < 1e-3);
            assert!((binding.hdr_max_fall_nits - 400.0).abs() < 1e-3);
            let expected_y_scale = 65535.0 / (876.0 * 64.0);
            assert!((binding.image_effect.yuv_range[1] - expected_y_scale).abs() < 1e-4);
            assert!((binding.image_effect.yuv_red[2] - 1.4746).abs() < 1e-4, "BT.2020 Cr->R");
            assert!(!bitmap.has_converted_texture());
            assert_eq!(counters.snapshot().gpu_conversions, 0);
        }

        // 5. Oriented bottom-up sRGB frame computes UV flip without intermediate pass
        {
            let tex = GpuTexture::new_with_format(gpu.device(), 16, 16, WGPUTextureFormat_RGBA8Unorm);
            let mut meta = make_meta(16, 16, FrameFormat::Rgba8, FrameColor::Srgb, false);
            meta.mirrored = true;
            let lease = budget.lease(meta, ()).unwrap();
            let bitmap = ProGpuSharedFrameBitmap::new(tex, None, lease);
            let binding = bitmap.direct_external_binding().expect("oriented sRGB direct binding");
            assert!(!binding.is_direct_passthrough_rgb);
            assert!(binding.orientation.origin_bottom_left);
            assert!(binding.orientation.mirrored);
            assert!((binding.orientation.uv_transform.m11 - (-1.0)).abs() < 1e-5);
            assert!((binding.orientation.uv_transform.m22 - (-1.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn drawing_context_draws_nv12_single_pass_zero_copy_and_retires_lease() {
        use crate::layer::ProGpuLayer;
        use ferroui_rendering_contracts::media::Colors;
        use ferroui_rendering_contracts::platform::IDrawingContextLayerImpl;
        use ferroui_rendering_contracts::Rect;
        use std::sync::atomic::AtomicUsize;
        use std::sync::Arc;
        use std::time::Instant;

        struct DropCounter(Arc<AtomicUsize>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let (w, h) = (16u32, 16u32);

        // Upload neutral mid-gray limited-range NV12 planes: Y=126 (~0.502), UV=(128, 128).
        let luma = GpuTexture::new_with_format(gpu.device(), w, h, WGPUTextureFormat_R8Unorm);
        let chroma = GpuTexture::new_with_format(gpu.device(), w / 2, h / 2, WGPUTextureFormat_RG8Unorm);
        gpu.device().enter();
        unsafe {
            use progpu_native_sys::webgpu::*;
            let upload_plane = |tex: WGPUTexture, pw: u32, ph: u32, bpp: u32, data: &[u8]| {
                let dst = WGPUTexelCopyTextureInfo {
                    texture: tex,
                    mipLevel: 0,
                    origin: WGPUOrigin3D { x: 0, y: 0, z: 0 },
                    aspect: WGPUTextureAspect_All,
                };
                let layout = WGPUTexelCopyBufferLayout {
                    offset: 0,
                    bytesPerRow: pw * bpp,
                    rowsPerImage: ph,
                };
                let size = WGPUExtent3D { width: pw, height: ph, depthOrArrayLayers: 1 };
                wgpuQueueWriteTexture(
                    gpu.device().queue(),
                    &dst,
                    data.as_ptr().cast(),
                    data.len(),
                    &layout,
                    &size,
                );
            };
            upload_plane(luma.raw(), w, h, 1, &vec![126u8; (w * h) as usize]);
            upload_plane(chroma.raw(), w / 2, h / 2, 2, &vec![128u8; ((w / 2) * (h / 2) * 2) as usize]);
        }

        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let drops = Arc::new(AtomicUsize::new(0));
        let lease = budget
            .lease(
                make_meta(w, h, FrameFormat::Nv12, FrameColor::Rec709Limited, true),
                DropCounter(drops.clone()),
            )
            .unwrap();
        let counters = lease.counters();
        let bitmap = Arc::new(ProGpuSharedFrameBitmap::new_nv12(luma, chroma, None, lease));

        let layer = ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(16, 16), Vector::new(96.0, 96.0));
        {
            let mut dc = layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            dc.draw_bitmap(
                &*bitmap,
                1.0,
                Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
                Rect::new(0.0, 0.0, 16.0, 16.0),
            );
            dc.dispose();
        }

        // Must have sampled dual-plane NV12 in a single pass with ZERO intermediate GPU conversion!
        assert!(!bitmap.has_converted_texture(), "single-pass NV12 must not materialize converted RGBA8 texture");
        assert_eq!(counters.snapshot().gpu_conversions, 0, "single-pass NV12 must run zero conversion passes");

        let px = layer.texture().expect("rendered NV12 layer").read();
        let center = &px[((8 * 16 + 8) * 4) as usize..((8 * 16 + 8) * 4 + 4) as usize];
        // Neutral limited-range Y=126 -> ~128 gray (exact linear/sRGB transfer ~120..135), R==G==B, A==255.
        assert_eq!(center[3], 255, "NV12 frame must render opaque: {center:?}");
        assert!((i16::from(center[0]) - i16::from(center[1])).abs() <= 2, "neutral gray R==G: {center:?}");
        assert!((i16::from(center[1]) - i16::from(center[2])).abs() <= 2, "neutral gray G==B: {center:?}");
        assert!((110..=145).contains(&center[0]), "expected mid-gray luma for Y=126, got {center:?}");

        bitmap.dispose();
        drop(bitmap);
        let deadline = Instant::now() + Duration::from_secs(5);
        while gpu.device().poll_frame_reads() {
            assert!(Instant::now() < deadline, "direct NV12 frame lease did not retire");
            std::thread::yield_now();
        }
        assert_eq!(drops.load(Ordering::SeqCst), 1, "direct NV12 lease retired once after GPU completion");
        assert_eq!(budget.usage().frames, 0, "frame budget released");
    }

    #[test]
    fn p010_fallback_conversion_uses_10bit_shader_and_tone_maps_hdr10() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let (w, h) = (16u32, 16u32);
        let luma = GpuTexture::new_with_format(gpu.device(), w, h, WGPUTextureFormat_R16Unorm);
        let chroma = GpuTexture::new_with_format(gpu.device(), w / 2, h / 2, WGPUTextureFormat_RG16Unorm);

        // 10-bit P010 limited-range neutral gray at ST.2084 PQ ~203 nits (PQ code ~0.58 ->
        // 10-bit limited code = 64 + round(0.58 * 876) = 572, MSB-aligned << 6 = 36608) and
        // neutral chroma = 512 << 6 = 32768. An 8-bit NV12 shader would misread chroma offset
        // 128/255 vs 32768/65535 and ignore PQ tone mapping.
        let y_u16: u16 = 572u16 << 6;
        let uv_u16: u16 = 512u16 << 6;
        let mut y_bytes = Vec::with_capacity((w * h * 2) as usize);
        for _ in 0..(w * h) {
            y_bytes.extend_from_slice(&y_u16.to_le_bytes());
        }
        let mut uv_bytes = Vec::with_capacity(((w / 2) * (h / 2) * 4) as usize);
        for _ in 0..((w / 2) * (h / 2)) {
            uv_bytes.extend_from_slice(&uv_u16.to_le_bytes());
            uv_bytes.extend_from_slice(&uv_u16.to_le_bytes());
        }
        gpu.device().enter();
        unsafe {
            use progpu_native_sys::webgpu::*;
            let upload = |tex: WGPUTexture, pw: u32, ph: u32, bpp: u32, data: &[u8]| {
                let dst = WGPUTexelCopyTextureInfo {
                    texture: tex,
                    mipLevel: 0,
                    origin: WGPUOrigin3D { x: 0, y: 0, z: 0 },
                    aspect: WGPUTextureAspect_All,
                };
                let layout = WGPUTexelCopyBufferLayout {
                    offset: 0,
                    bytesPerRow: pw * bpp,
                    rowsPerImage: ph,
                };
                let size = WGPUExtent3D { width: pw, height: ph, depthOrArrayLayers: 1 };
                wgpuQueueWriteTexture(
                    gpu.device().queue(),
                    &dst,
                    data.as_ptr().cast(),
                    data.len(),
                    &layout,
                    &size,
                );
            };
            upload(luma.raw(), w, h, 2, &y_bytes);
            upload(chroma.raw(), w / 2, h / 2, 4, &uv_bytes);
        }

        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let lease = budget
            .lease(make_meta(w, h, FrameFormat::P010, FrameColor::Bt2020PqLimited, true), ())
            .unwrap();
        let bitmap = ProGpuSharedFrameBitmap::new_p010(
            luma,
            chroma,
            None,
            lease,
            Some(HdrMasteringMetadata { max_cll_nits: 1000.0, max_fall_nits: 400.0 }),
        );
        let converted = bitmap.texture(&gpu).expect("P010 fallback texture must convert");
        let px = converted.read();
        let center = &px[((8 * 16 + 8) * 4) as usize..][..4];
        assert_eq!(center[3], 255, "P010 fallback must be opaque: {center:?}");
        assert!(
            (i16::from(center[0]) - i16::from(center[1])).abs() <= 2
                && (i16::from(center[1]) - i16::from(center[2])).abs() <= 2,
            "P010 neutral chroma must produce neutral gray (no 8-bit chroma offset tint): {center:?}"
        );
        // 203 nits PQ -> hdrLinear ~1.0 -> Reinhard(1.0) ~0.52 -> sRGB ~188 (whereas an 8-bit NV12
        // path without PQ EOTF would output ~142). Verify tone-mapped mid-bright sRGB range.
        assert!(
            (170..=215).contains(&center[0]),
            "expected PQ-tonemapped ~188 gray for 203-nit P010 luma, got {center:?}"
        );
    }

    #[test]
    fn oriented_and_cropped_frame_matches_between_direct_and_fallback_paths() {
        use crate::layer::ProGpuLayer;
        use ferroui_rendering_contracts::media::Colors;
        use ferroui_rendering_contracts::platform::IDrawingContextLayerImpl;
        use ferroui_rendering_contracts::Rect;

        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        // 16x16 texture with visible sub-rect [4, 2, 8, 4] (4 quadrants inside visible rect):
        //   TL=[255,0,0,255], TR=[0,255,0,255], BL=[0,0,255,255], BR=[255,255,0,255].
        // Outside visible rect is dark gray [20,20,20,255].
        let (w, h) = (16u32, 16u32);
        let mut pixels = vec![20u8; (w * h * 4) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[3] = 255;
        }
        for y in 2..6u32 {
            for x in 4..12u32 {
                let color = match (x >= 8, y >= 4) {
                    (false, false) => [255u8, 0, 0, 255],     // TL: Red
                    (true, false) => [0u8, 255, 0, 255],      // TR: Green
                    (false, true) => [0u8, 0, 255, 255],      // BL: Blue
                    (true, true) => [255u8, 255, 0, 255],     // BR: Yellow
                };
                let idx = ((y * w + x) * 4) as usize;
                pixels[idx..idx + 4].copy_from_slice(&color);
            }
        }

        let make_frame = || {
            let tex = GpuTexture::new_with_format(gpu.device(), w, h, WGPUTextureFormat_RGBA8Unorm);
            tex.write(&pixels);
            let mut meta = make_meta(w, h, FrameFormat::Rgba8, FrameColor::Srgb, true);
            meta.visible = FrameRegion { x: 4, y: 2, width: 8, height: 4 };
            meta.rotation = FrameRotation::Clockwise90;
            let budget = FrameBudget::new(FrameBudgetLimits::default());
            let lease = budget.lease(meta, ()).unwrap();
            ProGpuSharedFrameBitmap::new(tex, None, lease)
        };

        // 90 deg CW on 8x4 visible rect -> oriented size is 4x8:
        //   TL becomes Blue (was BL), TR becomes Red (was TL),
        //   BL becomes Yellow (was BR), BR becomes Green (was TR).
        let direct_bmp = make_frame();
        assert_eq!(direct_bmp.pixel_size(), PixelSize::new(4, 8));
        let layer = ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(4, 8), Vector::new(96.0, 96.0));
        {
            let mut dc = layer.create_drawing_context();
            dc.clear(Colors::TRANSPARENT);
            dc.draw_bitmap(&direct_bmp, 1.0, Rect::new(0.0, 0.0, 4.0, 8.0), Rect::new(0.0, 0.0, 4.0, 8.0));
            dc.dispose();
        }
        assert!(!direct_bmp.has_converted_texture(), "direct path must stay single-pass");
        let direct_px = layer.texture().expect("direct layer").read();

        let fallback_bmp = make_frame();
        let fallback_px = fallback_bmp.texture(&gpu).expect("fallback texture").read();

        let sample = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
            let i = (y * 4 + x) * 4;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        for &(x, y, expected, label) in &[
            (0, 1, [0, 0, 255, 255], "TL=Blue"),
            (3, 1, [255, 0, 0, 255], "TR=Red"),
            (0, 6, [255, 255, 0, 255], "BL=Yellow"),
            (3, 6, [0, 255, 0, 255], "BR=Green"),
        ] {
            let fb = sample(&fallback_px, x, y);
            let dr = sample(&direct_px, x, y);
            assert_eq!(fb, expected, "fallback {label} mismatch: got {fb:?}");
            assert_eq!(dr, expected, "direct {label} mismatch: got {dr:?}");
        }
    }
}
