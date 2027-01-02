//! Browser WebGPU shared media frame interop (`BROWSER_TRANSFERRED_FRAME`) for ProGPU on
//! `wasm32-unknown-emscripten`.
//!
//! When the active browser bridge supports zero-copy `GPUDevice.importExternalTexture`
//! (`progpu_native_browser_bridge_supports_external_texture() != 0`), emits PGPU opcode 75
//! (`progpu_native_browser_bridge_import_external_video_frame`) to bind the WebCodecs `VideoFrame`
//! directly without `copyExternalImageToTexture`. On WebGL2 fallback or when external-texture
//! import is unavailable, automatically falls back to PGPU opcode 74
//! (`GPUQueue.copyExternalImageToTexture`) into a pooled WebGPU `RGBA8Unorm` [`GpuTexture`].
//! Forwards `Srgb`, `Rec709Full`, `Rec709Limited`, and `NV12` metadata lazily with zero CPU copies.

use crate::gpu::Gpu;
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease, FrameRotation,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::PixelSize;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

/// Color space & option flags matching `progpu_native_browser_bridge.h` (PGPU opcode 75).
const BROWSER_EXTERNAL_VIDEO_COLOR_SRGB: u32 = 0;
const BROWSER_EXTERNAL_VIDEO_FLAG_FLIP_Y: u32 = 1 << 8;
const BROWSER_EXTERNAL_VIDEO_FLAG_ALLOW_COPY_FALLBACK: u32 = 1 << 9;

#[cfg(target_os = "emscripten")]
fn bridge_supports_external_texture() -> bool {
    // SAFETY: pure capability query on the browser WebGPU bridge.
    unsafe {
        progpu_native_sys::browser::progpu_native_browser_bridge_is_ready() != 0
            && progpu_native_sys::browser::progpu_native_browser_bridge_supports_external_texture()
                != 0
    }
}

#[cfg(target_os = "emscripten")]
fn bridge_import_external_video_frame(
    device: &crate::device::ProGpuDevice,
    external_texture_id: u32,
    frame_id: u32,
    color_space_flags: u32,
) -> bool {
    if device.is_lost() || external_texture_id == 0 || frame_id == 0 {
        return false;
    }
    // SAFETY: `device.device()` is the live browser bridge handle and `external_texture_id` is a
    // live pooled bridge texture handle (`kind == 2`, `dst.raw()`) reused in place.
    unsafe {
        if progpu_native_sys::browser::progpu_native_browser_bridge_is_ready() == 0 {
            return false;
        }
        progpu_native_sys::browser::progpu_native_browser_bridge_import_external_video_frame(
            device.device() as usize,
            frame_id,
            external_texture_id,
            color_space_flags,
        ) != 0
    }
}

#[cfg(all(not(target_os = "emscripten"), test))]
fn bridge_supports_external_texture() -> bool {
    TEST_SUPPORTS_EXTERNAL_TEXTURE.with(|flag| flag.get())
}

#[cfg(all(not(target_os = "emscripten"), test))]
fn bridge_import_external_video_frame(
    device: &crate::device::ProGpuDevice,
    external_texture_id: u32,
    frame_id: u32,
    color_space_flags: u32,
) -> bool {
    if device.is_lost() || external_texture_id == 0 || frame_id == 0 {
        return false;
    }
    TEST_IMPORT_EXTERNAL_HOOK.with(|hook| {
        hook.borrow_mut()
            .as_mut()
            .is_some_and(|callback| callback(device, external_texture_id, frame_id, color_space_flags))
    })
}

/// Converts a `WGPUTexture` handle into the 32-bit browser bridge resource ID (on wasm32 pointers
/// are already 32-bit handle IDs; on 64-bit host tests fold high/low halves to avoid truncating a
/// 4 GiB-aligned pointer to 0).
fn external_texture_handle_id(raw: progpu_native_sys::webgpu::WGPUTexture) -> u32 {
    let addr = raw as usize;
    #[cfg(target_pointer_width = "32")]
    {
        addr as u32
    }
    #[cfg(not(target_pointer_width = "32"))]
    {
        if addr == 0 {
            return 0;
        }
        let folded = (addr as u32) ^ ((addr >> 32) as u32);
        if folded == 0 { 1 } else { folded }
    }
}

/// Composition GPU external-objects feature backed by ProGPU's browser JS-WebGPU bridge.
pub struct ProGpuBrowserExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
}

impl ProGpuBrowserExternalObjectsFeature {
    /// Creates the browser WebGPU external-objects feature.
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64) -> Self {
        Self { gpu, generation }
    }
}

/// WebCodecs `VideoFrame` lazily imported zero-copy via PGPU opcode 75 (`GPUExternalTexture`) or
/// copied into a pooled WebGPU `GpuTexture` via PGPU opcode 74 on WebGL2 / fallback backends.
pub struct ProGpuBrowserImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    frame_id: u32,
    properties: PlatformGraphicsExternalImageProperties,
    bitmap: RefCell<Option<Arc<SharedBitmapImpl>>>,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuBrowserImportedImage {
    fn dispose(&self) {
        self.bitmap.borrow_mut().take();
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuBrowserImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        // A transferred browser `VideoFrame` has `device: None` until imported by the compositor
        // (`WebGlFrameProducer::produce_transferred`); also accept explicit `Context(0)`.
        if m.device.is_some() && m.device != Some(DeviceIdentity::Context(0)) {
            return Err(FrameError::DeviceMismatch);
        }
        if m.width as i32 != self.properties.width
            || m.height as i32 != self.properties.height
            || m.top_left_origin != self.properties.top_left_origin
        {
            return Err(FrameError::InvalidDimensions);
        }
        // WebCodecs `VideoFrame` can report either packed RGBA8 or hardware NV12 while WebGPU
        // (`importExternalTexture` / `copyExternalImageToTexture`) presents RGB texels directly.
        let format_admitted = matches!(m.format, FrameFormat::Rgba8 | FrameFormat::Nv12)
            && self.properties.format == PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm;
        if !format_admitted || m.alpha == FrameAlpha::Straight {
            return Err(FrameError::UnsupportedFormat);
        }
        match m.color {
            FrameColor::Srgb => {}
            FrameColor::Rec709Full | FrameColor::Rec709Limited if m.alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        if let Some(bitmap) = self.bitmap.borrow().as_ref() {
            return Ok(bitmap.clone());
        }
        if self.frame_id == 0 {
            return Err(FrameError::MissingImporter);
        }
        crate::shared_frame::release_retired();

        // For unrotated, unmirrored, uncropped sRGB RGBA8 frames, hardware `flipY` produces
        // top-left premultiplied sRGB in one operation. For Rec.709, rotated, mirrored, or
        // sub-cropped frames, keep `flip_y = false` so `ProGpuSharedFrameBitmap` preserves exact
        // color-space, crop, and orientation metadata for its single shader pass without
        // double-flipping.
        let uncropped = m.visible.x == 0
            && m.visible.y == 0
            && (m.visible.width == 0 || m.visible.width == m.width)
            && (m.visible.height == 0 || m.visible.height == m.height);
        let is_direct_srgb = m.color == FrameColor::Srgb
            && m.format == FrameFormat::Rgba8
            && m.rotation == FrameRotation::None
            && !m.mirrored
            && uncropped;
        let flip_y = is_direct_srgb && !m.top_left_origin;

        // Acquire a single pooled `RenderAttachment | TextureBinding | CopyDst` texture reused
        // across both opcode 75 (as the bridge's `fallback_texture_handle` / external-blit target)
        // and opcode 74 fallback, avoiding any wasted dedicated `GpuTexture::new_image` allocation.
        let dst = self.gpu.texture_of_size(m.width, m.height);

        // Fast zero-copy path: PGPU opcode 75 (`GPUDevice.importExternalTexture`), eliminating
        // `copyExternalImageToTexture` when the browser WebGPU bridge advertises support.
        if bridge_supports_external_texture() {
            let external_texture_id = external_texture_handle_id(dst.raw());
            let mut flags =
                BROWSER_EXTERNAL_VIDEO_COLOR_SRGB | BROWSER_EXTERNAL_VIDEO_FLAG_ALLOW_COPY_FALLBACK;
            if flip_y {
                flags |= BROWSER_EXTERNAL_VIDEO_FLAG_FLIP_Y;
            }
            if bridge_import_external_video_frame(
                self.gpu.device(),
                external_texture_id,
                self.frame_id,
                flags,
            ) {
                dst.changed();
                frame.counters().gpu_import();
                let bitmap: Arc<SharedBitmapImpl> = if is_direct_srgb {
                    let size = PixelSize::new(dst.width() as i32, dst.height() as i32);
                    Arc::new(ProGpuSharedFrameBitmap::new_converted(
                        dst,
                        size,
                        m.alpha == FrameAlpha::Opaque,
                    ))
                } else {
                    Arc::new(ProGpuSharedFrameBitmap::new(dst, None, frame))
                };
                *self.bitmap.borrow_mut() = Some(bitmap.clone());
                return Ok(bitmap);
            }
        }

        // Automatic fallback: PGPU opcode 74 (`GPUQueue.copyExternalImageToTexture`) into the same
        // pooled `RGBA8Unorm` texture (WebGL2 fallback or browsers without `importExternalTexture`).
        if !self.gpu.device().copy_external_video_frame(
            dst.raw(),
            self.frame_id,
            m.width,
            m.height,
            flip_y,
        ) {
            notes::note_once(
                "progpu-browser-media-import-failed",
                "ProGPU browser WebGPU bridge could not import or copy a transferred VideoFrame",
            );
            return Err(FrameError::MissingImporter);
        }
        dst.changed();
        frame.counters().gpu_import();
        let bitmap: Arc<SharedBitmapImpl> = if is_direct_srgb {
            let size = PixelSize::new(dst.width() as i32, dst.height() as i32);
            Arc::new(ProGpuSharedFrameBitmap::new_converted(
                dst,
                size,
                m.alpha == FrameAlpha::Opaque,
            ))
        } else {
            Arc::new(ProGpuSharedFrameBitmap::new(dst, None, frame))
        };
        *self.bitmap.borrow_mut() = Some(bitmap.clone());
        Ok(bitmap)
    }

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuBrowserExternalObjectsFeature {
    fn shared_context_id(&self) -> Option<u64> {
        None
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::BROWSER_TRANSFERRED_FRAME.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::BROWSER_TRANSFERRED_FRAME) {
            panic!("Importing this platform handle is not supported");
        }
        // Import lazily on first `acquire_shared_bitmap` so multiple consumers sharing one
        // `FrameLease` reuse the imported bitmap without consuming the `VideoFrame` twice,
        // and stale/cancelled frames never allocate GPU textures or touch JS.
        let frame_id = u32::try_from(handle.handle()).unwrap_or(0);
        Rc::new(ProGpuBrowserImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            frame_id,
            properties,
            bitmap: RefCell::new(None),
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(&self, _handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::BROWSER_TRANSFERRED_FRAME {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(all(not(target_os = "emscripten"), test))]
type TestCopyHook = Box<
    dyn FnMut(&crate::device::ProGpuDevice, progpu_native_sys::webgpu::WGPUTexture, u32, u32, u32, bool) -> bool,
>;

#[cfg(all(not(target_os = "emscripten"), test))]
type TestImportExternalHook =
    Box<dyn FnMut(&crate::device::ProGpuDevice, u32, u32, u32) -> bool>;

#[cfg(all(not(target_os = "emscripten"), test))]
ferroui_rendering_contracts::ferro_thread_local! {
    static TEST_COPY_HOOK: RefCell<Option<TestCopyHook>> = RefCell::new(None);
    static TEST_SUPPORTS_EXTERNAL_TEXTURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TEST_IMPORT_EXTERNAL_HOOK: RefCell<Option<TestImportExternalHook>> = RefCell::new(None);
}

#[cfg(all(not(target_os = "emscripten"), test))]
pub(crate) fn invoke_test_copy_hook(
    device: &crate::device::ProGpuDevice,
    dst: progpu_native_sys::webgpu::WGPUTexture,
    frame_id: u32,
    width: u32,
    height: u32,
    flip_y: bool,
) -> bool {
    TEST_COPY_HOOK.with(|hook| {
        hook.borrow_mut()
            .as_mut()
            .is_some_and(|callback| callback(device, dst, frame_id, width, height, flip_y))
    })
}

#[cfg(all(not(target_os = "emscripten"), test))]
mod tests {
    use super::*;
    use crate::device::ProGpuDevice;
    use crate::layer::ProGpuLayer;
    use ferroui_rendering_contracts::media::Colors;
    use ferroui_rendering_contracts::platform::{IDrawingContextLayerImpl, PlatformHandle};
    use ferroui_rendering_contracts::rendering::composition::frames::{
        FrameBudget, FrameBudgetLimits, FrameIdentity, FrameMetadata, FramePlane, FrameRegion,
        FrameRotation,
    };
    use ferroui_rendering_contracts::{Rect, Vector};
    use std::cell::Cell;
    use std::time::Duration;

    fn frame_metadata(
        width: u32,
        height: u32,
        generation: u64,
        device: Option<DeviceIdentity>,
        color: FrameColor,
        top_left_origin: bool,
    ) -> FrameMetadata {
        FrameMetadata {
            identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format: FrameFormat::Rgba8,
            color,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin,
            timestamp: Duration::ZERO,
            device,
            device_generation: generation,
            planes: vec![FramePlane {
                offset: 0,
                stride: u64::from(width) * 4,
                length: u64::from(width) * u64::from(height) * 4,
            }],
            retained_bytes: u64::from(width) * u64::from(height) * 4,
        }
    }

    fn properties(
        width: u32,
        height: u32,
        top_left_origin: bool,
    ) -> PlatformGraphicsExternalImageProperties {
        PlatformGraphicsExternalImageProperties {
            width: width as i32,
            height: height as i32,
            format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            memory_size: u64::from(width) * u64::from(height) * 4,
            memory_offset: 0,
            top_left_origin,
            vulkan_properties: None,
            dma_buf_properties: None,
        }
    }

    #[test]
    fn browser_external_objects_validates_transferred_frames_lazily_and_reuses_pooled_textures() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        TEST_SUPPORTS_EXTERNAL_TEXTURE.with(|flag| flag.set(false));
        TEST_IMPORT_EXTERNAL_HOOK.with(|slot| *slot.borrow_mut() = None);

        let gpu = Gpu::new(device);
        let generation = 7u64;
        let feature = ProGpuBrowserExternalObjectsFeature::new(gpu.clone(), generation);
        assert_eq!(feature.shared_context_id(), None);
        assert_eq!(feature.shared_context_generation(), generation);
        assert_eq!(
            feature.supported_image_handle_types(),
            vec![HandleTypes::BROWSER_TRANSFERRED_FRAME]
        );
        assert_eq!(
            feature.get_synchronization_capabilities(HandleTypes::BROWSER_TRANSFERRED_FRAME),
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
        );

        let calls = Rc::new(RefCell::new(Vec::<(u32, u32, u32, bool, usize)>::new()));
        let fail_next = Rc::new(Cell::new(false));
        TEST_COPY_HOOK.with(|slot| {
            let calls = calls.clone();
            let fail_next = fail_next.clone();
            *slot.borrow_mut() = Some(Box::new(move |dev, dst, frame_id, width, height, flip_y| {
                calls.borrow_mut().push((frame_id, width, height, flip_y, dst as usize));
                if fail_next.replace(false) {
                    return false;
                }
                // Write a solid top/bottom pattern (top=red, bottom=blue; flipped when flip_y).
                let mut pixels = vec![0u8; (width * height * 4) as usize];
                for y in 0..height {
                    let top = if flip_y { y >= height / 2 } else { y < height / 2 };
                    let rgba = if top { [240u8, 30, 20, 255] } else { [20u8, 40, 230, 255] };
                    for x in 0..width {
                        let i = ((y * width + x) * 4) as usize;
                        pixels[i..i + 4].copy_from_slice(&rgba);
                    }
                }
                dev.write_rgba8(dst, width, height, &pixels);
                true
            }));
        });

        let budget = FrameBudget::new(FrameBudgetLimits::default());

        // 1. `import_image` must be lazy (no copy until `acquire_shared_bitmap`).
        let handle: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(42, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported = feature.import_image(handle, properties(8, 8, true));
        assert!(calls.borrow().is_empty(), "import_image must not eagerly consume VideoFrame");

        // 2. Rejects mismatched device, stale generation, origin mismatch, straight alpha, non-opaque Rec.709.
        let bad_device = frame_metadata(
            8,
            8,
            generation,
            Some(DeviceIdentity::Context(99)),
            FrameColor::Srgb,
            true,
        );
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(bad_device, ()).unwrap()).err(),
            Some(FrameError::DeviceMismatch)
        );
        let stale = frame_metadata(8, 8, generation + 1, None, FrameColor::Srgb, true);
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(stale, ()).unwrap()).err(),
            Some(FrameError::StaleGeneration)
        );
        let bad_origin = frame_metadata(8, 8, generation, None, FrameColor::Srgb, false);
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(bad_origin, ()).unwrap()).err(),
            Some(FrameError::InvalidDimensions)
        );
        let mut straight = frame_metadata(8, 8, generation, None, FrameColor::Srgb, true);
        straight.alpha = FrameAlpha::Straight;
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(straight, ()).unwrap()).err(),
            Some(FrameError::UnsupportedFormat)
        );
        let mut non_opaque_709 = frame_metadata(8, 8, generation, None, FrameColor::Rec709Limited, true);
        non_opaque_709.alpha = FrameAlpha::Premultiplied;
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(non_opaque_709, ()).unwrap()).err(),
            Some(FrameError::UnsupportedColor)
        );
        assert!(calls.borrow().is_empty(), "failed validation must not touch bridge copy");

        // 3. Bridge failure returns `MissingImporter` cleanly without caching.
        fail_next.set(true);
        let meta = frame_metadata(8, 8, generation, None, FrameColor::Srgb, true);
        assert_eq!(
            imported.acquire_shared_bitmap(budget.lease(meta.clone(), ()).unwrap()).err(),
            Some(FrameError::MissingImporter)
        );
        assert_eq!(calls.borrow().len(), 1);

        // 4. `device: None` (what `WebGlFrameProducer::produce_transferred` emits) succeeds,
        //    renders actual pixels, and caches on idempotent re-acquire.
        let lease = budget.lease(meta, ()).unwrap();
        let counters = lease.counters();
        let bitmap = imported
            .acquire_shared_bitmap(lease.clone())
            .expect("device: None must succeed");
        let bitmap_again = imported
            .acquire_shared_bitmap(lease)
            .expect("idempotent re-acquire");
        assert!(Arc::ptr_eq(&bitmap, &bitmap_again));
        assert_eq!(calls.borrow().len(), 2);
        assert_eq!(calls.borrow()[1].0, 42);
        assert!(!calls.borrow()[1].3, "top_left_origin=true uses flip_y=false");
        assert_eq!(counters.snapshot().gpu_imports, 1);
        assert_eq!(counters.snapshot().preview.attempts, 0);

        let layer = ProGpuLayer::new(Some(gpu.clone()), PixelSize::new(16, 16), Vector::new(96.0, 96.0));
        let mut dc = layer.create_drawing_context();
        dc.clear(Colors::WHITE);
        dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(0.0, 0.0, 16.0, 16.0));
        dc.dispose();
        let pixels = layer.texture().expect("layer rendered").read();
        let top_px = &pixels[((2 * 16 + 4) * 4) as usize..][..4];
        let bot_px = &pixels[((12 * 16 + 4) * 4) as usize..][..4];
        assert_eq!(top_px, &[240, 30, 20, 255]);
        assert_eq!(bot_px, &[20, 40, 230, 255]);

        // 5. Releasing the bitmap returns the pooled texture for the next frame of the same size.
        let first_tex = calls.borrow()[1].4;
        imported.dispose();
        bitmap.dispose();
        drop(bitmap_again);
        drop(bitmap);

        let handle2: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(43, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported2 = feature.import_image(handle2, properties(8, 8, false));
        let meta2 = frame_metadata(
            8,
            8,
            generation,
            Some(DeviceIdentity::Context(0)),
            FrameColor::Srgb,
            false,
        );
        let bitmap2 = imported2
            .acquire_shared_bitmap(budget.lease(meta2, ()).unwrap())
            .expect("Context(0) and bottom-up sRGB must succeed");
        assert_eq!(calls.borrow().last().unwrap().0, 43);
        assert!(calls.borrow().last().unwrap().3, "bottom-up sRGB uses hardware flip_y=true");
        assert_eq!(calls.borrow().last().unwrap().4, first_tex, "pooled texture reused without churn");
        imported2.dispose();
        bitmap2.dispose();
        drop(bitmap2);

        // 6. Rec709Limited + NV12 metadata forwarding + bottom-up defers flip to shader.
        let handle3: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(44, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported3 = feature.import_image(handle3, properties(8, 8, false));
        let mut meta3 = frame_metadata(8, 8, generation, None, FrameColor::Rec709Limited, false);
        meta3.format = FrameFormat::Nv12;
        meta3.planes = vec![
            FramePlane { offset: 0, stride: 8, length: 64 },
            FramePlane { offset: 64, stride: 8, length: 32 },
        ];
        meta3.retained_bytes = 96;
        let bitmap3 = imported3
            .acquire_shared_bitmap(budget.lease(meta3, ()).unwrap())
            .expect("Rec709Limited NV12 must succeed");
        assert!(!calls.borrow().last().unwrap().3, "Rec709Limited defers flip to shader");
        let shared3 = bitmap3
            .as_any()
            .downcast_ref::<ProGpuSharedFrameBitmap>()
            .unwrap();
        assert_eq!(shared3.color(), FrameColor::Rec709Limited);
        assert_eq!(shared3.format(), FrameFormat::Nv12);
        imported3.dispose();
        bitmap3.dispose();
        drop(bitmap3);

        // 7. Opcode 75 zero-copy `importExternalTexture` bypasses opcode 74 copy when supported,
        //    and falls back automatically to opcode 74 when opcode 75 returns false.
        let opcode75_calls = Rc::new(RefCell::new(Vec::<(u32, u32, u32)>::new()));
        let fail_opcode75 = Rc::new(Cell::new(false));
        TEST_SUPPORTS_EXTERNAL_TEXTURE.with(|flag| flag.set(true));
        TEST_IMPORT_EXTERNAL_HOOK.with(|slot| {
            let opcode75_calls = opcode75_calls.clone();
            let fail_opcode75 = fail_opcode75.clone();
            *slot.borrow_mut() = Some(Box::new(move |_dev, ext_tex_id, frame_id, flags| {
                opcode75_calls.borrow_mut().push((ext_tex_id, frame_id, flags));
                !fail_opcode75.replace(false)
            }));
        });
        let copy_count_before = calls.borrow().len();
        let handle_zc: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(50, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported_zc = feature.import_image(handle_zc, properties(8, 8, false));
        let meta_zc = frame_metadata(8, 8, generation, None, FrameColor::Srgb, false);
        let bitmap_zc = imported_zc
            .acquire_shared_bitmap(budget.lease(meta_zc, ()).unwrap())
            .expect("opcode 75 zero-copy import must succeed");
        assert_eq!(opcode75_calls.borrow().len(), 1);
        assert_eq!(opcode75_calls.borrow()[0].1, 50);
        assert_ne!(opcode75_calls.borrow()[0].2 & BROWSER_EXTERNAL_VIDEO_FLAG_FLIP_Y, 0);
        assert_ne!(
            opcode75_calls.borrow()[0].2 & BROWSER_EXTERNAL_VIDEO_FLAG_ALLOW_COPY_FALLBACK,
            0
        );
        assert_eq!(
            calls.borrow().len(),
            copy_count_before,
            "zero-copy opcode 75 must not invoke opcode 74 copy"
        );
        imported_zc.dispose();
        bitmap_zc.dispose();
        drop(bitmap_zc);

        // When opcode 75 fails, automatic fallback executes opcode 74 cleanly.
        fail_opcode75.set(true);
        let handle_fb: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(51, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported_fb = feature.import_image(handle_fb, properties(8, 8, true));
        let meta_fb = frame_metadata(8, 8, generation, None, FrameColor::Srgb, true);
        let bitmap_fb = imported_fb
            .acquire_shared_bitmap(budget.lease(meta_fb, ()).unwrap())
            .expect("opcode 74 automatic fallback must succeed");
        assert_eq!(opcode75_calls.borrow().len(), 2);
        assert_eq!(calls.borrow().len(), copy_count_before + 1);
        imported_fb.dispose();
        bitmap_fb.dispose();
        drop(bitmap_fb);

        // 8. Device loss refuses further acquisitions with `StaleGeneration`.
        gpu.device().mark_lost();
        let handle4: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(45, Some(HandleTypes::BROWSER_TRANSFERRED_FRAME)));
        let imported4 = feature.import_image(handle4, properties(8, 8, true));
        let meta4 = frame_metadata(8, 8, generation, None, FrameColor::Srgb, true);
        assert_eq!(
            imported4.acquire_shared_bitmap(budget.lease(meta4, ()).unwrap()).err(),
            Some(FrameError::StaleGeneration)
        );

        TEST_SUPPORTS_EXTERNAL_TEXTURE.with(|flag| flag.set(false));
        TEST_IMPORT_EXTERNAL_HOOK.with(|slot| *slot.borrow_mut() = None);
        TEST_COPY_HOOK.with(|slot| *slot.borrow_mut() = None);
    }
}
