//! A producer media frame (video or camera) shared with the ProGPU backend without any CPU copy.
//!
//! Producer storage is wrapped as an external `WGPUTexture` on the device and lazily converted on
//! first draw into a pooled premultiplied `RGBA8Unorm` [`GpuTexture`] by a single GPU shader pass
//! (handling BGRA/RGBA, NV12 Y+UV, BT.1886 Rec.709→sRGB, bottom-up origin, and opaque alpha).
//! The producer's [`FrameLease`] stays retained inside a [`GpuCompletion`] until the GPU queue
//! finishes reading the external texture (`wgpuQueueOnSubmittedWorkDone`), after which it is
//! returned automatically without blocking.
//!
//! Because `IBitmapImpl` is `Send + Sync` while `Rc<GpuTexture>` belongs to the render thread,
//! GPU texture slots live in a render-thread table keyed by a monotonic bitmap id; dropping or
//! disposing a bitmap on any thread enqueues its id for retirement on the render thread.

use crate::gpu::{Gpu, GpuTexture};
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::IBitmapImpl;
use ferroui_rendering_contracts::rendering::composition::frames::{
    FrameAlpha, FrameColor, FrameFormat, FrameLease, GpuCompletion, GpuTransferReason,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread::ThreadId;

static NEXT_FRAME_BITMAP_ID: AtomicU64 = AtomicU64::new(1);
static RETIRED_FRAME_BITMAPS: Mutex<Vec<(ThreadId, u64)>> = Mutex::new(Vec::new());

struct FrameGpuSlot {
    /// External source texture (RGBA/BGRA or NV12 luma plane) until converted.
    source: Option<Rc<GpuTexture>>,
    /// External chroma plane for two-plane NV12 frames until converted.
    chroma: Option<Rc<GpuTexture>>,
    /// Optional platform import owner (e.g. `IMetalExternalTexture`) kept alive until converted.
    owner: Option<Rc<dyn Any>>,
    /// Converted premultiplied `RGBA8Unorm` texture cached for subsequent draws of this frame.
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

/// A shared GPU media frame (or timeline-semaphore snapshot) rendered natively by ProGPU.
pub struct ProGpuSharedFrameBitmap {
    id: u64,
    owner_thread: ThreadId,
    retired: AtomicBool,
    device_id: u64,
    pixel_size: PixelSize,
    rec709: bool,
    bottom_up: bool,
    opaque: bool,
    limited_range: bool,
    conversion: GpuTransferReason,
    /// Producer lease held until the GPU conversion pass has been submitted and attached to a
    /// `GpuCompletion`. `None` once converted, disposed, or for pre-converted snapshots.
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
        let rec709 = metadata.color == FrameColor::Rec709Full;
        let conversion = if rec709 {
            GpuTransferReason::ColorSpaceConversion
        } else if metadata.format != FrameFormat::Rgba8 || !metadata.top_left_origin {
            GpuTransferReason::PixelFormatConversion
        } else {
            GpuTransferReason::DeviceCompatibility
        };
        let id = NEXT_FRAME_BITMAP_ID.fetch_add(1, Ordering::Relaxed);
        let device_id = source.device().id();
        let pixel_size = PixelSize::new(metadata.width as i32, metadata.height as i32);
        let bottom_up = !metadata.top_left_origin;
        let opaque = metadata.alpha == FrameAlpha::Opaque;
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
            rec709,
            bottom_up,
            opaque,
            limited_range: false,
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
        release_retired();
        let metadata = frame.metadata();
        let id = NEXT_FRAME_BITMAP_ID.fetch_add(1, Ordering::Relaxed);
        let device_id = luma.device().id();
        let pixel_size = PixelSize::new(metadata.width as i32, metadata.height as i32);
        let bottom_up = !metadata.top_left_origin;
        let limited_range = metadata.color == FrameColor::Rec709Limited;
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
            rec709: true,
            bottom_up,
            opaque: true,
            limited_range,
            conversion: GpuTransferReason::PixelFormatConversion,
            frame: Mutex::new(Some(frame)),
        }
    }

    /// Creates a frame bitmap backed by an already-converted premultiplied `RGBA8Unorm` texture
    /// (for timeline-semaphore snapshots or browser `copyExternalImageToTexture` uploads).
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "emscripten", test))]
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
            rec709: false,
            bottom_up: false,
            opaque,
            limited_range: false,
            conversion: GpuTransferReason::DeviceCompatibility,
            frame: Mutex::new(None),
        }
    }

    /// Identifier of the owning [`crate::ProGpuDevice`].
    pub(crate) fn device_id(&self) -> u64 {
        self.device_id
    }

    /// Whether the converted texture is known opaque.
    pub(crate) fn is_opaque(&self) -> bool {
        self.opaque
    }

    /// Returns the premultiplied `RGBA8Unorm` texture for this frame on `gpu`, performing the
    /// single GPU conversion pass on first draw and scheduling non-blocking lease retirement.
    pub(crate) fn texture(&self, gpu: &Gpu) -> Option<Rc<GpuTexture>> {
        release_retired();
        if gpu.device().id() != self.device_id || gpu.device().is_lost() {
            return None;
        }
        FRAME_SLOTS.try_with(|slots| {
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
            let converted = match &slot.chroma {
                Some(chroma) => gpu.convert_nv12_texture(&source, chroma, self.limited_range, self.bottom_up)?,
                None => gpu.convert_frame_texture(&source, self.rec709, self.bottom_up, self.opaque)?,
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
        }).ok().flatten()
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
            "GPU frame export requires an explicit counted capture",
        ))
    }

    fn dispose(&self) {
        self.retire();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
