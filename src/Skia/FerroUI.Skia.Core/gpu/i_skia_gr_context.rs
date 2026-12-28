use super::ISkiaGpu;
use skia_safe::{Image, ImageInfo, MipmapMode, RuntimeEffect, SamplingOptions, Surface, SurfaceProps};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

/// The Skia GPU backend a context runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkiaGpuBackend {
    /// Skia's Graphite backend.
    Graphite,
    /// Skia's Ganesh backend.
    Ganesh,
}

/// Skia's GPU context, independent of the Skia GPU backend in use.
///
/// The backend's drawing code needs only a handful of operations from the
/// GPU context: creating offscreen surfaces, flushing recorded work and
/// reading surfaces back. A Graphite implementation backs them with a
/// context and its recorder, a Ganesh one with a direct context.
pub trait ISkiaGrContext {
    /// Direct imported images are bound to one context generation.
    fn frame_context_id(&self) -> Option<u64> {
        None
    }

    /// Retains producer storage until the commands about to be recorded finish.
    fn retain_frame(
        &self,
        _frame: ferroui_rendering_contracts::rendering::composition::frames::FrameLease,
    ) -> Result<(), ferroui_rendering_contracts::rendering::composition::frames::FrameError> {
        Err(ferroui_rendering_contracts::rendering::composition::frames::FrameError::MissingImporter)
    }

    /// The Skia GPU backend of the context.
    fn backend(&self) -> SkiaGpuBackend;

    /// Creates an offscreen GPU surface.
    fn create_surface(
        &self,
        image_info: &ImageInfo,
        surface_props: &SurfaceProps,
    ) -> Option<Surface>;

    /// The largest render target the context can create, when known.
    fn max_render_target_size(&self) -> Option<i32>;

    /// Sends all pending drawing to the GPU.
    fn flush(&self);

    /// Tells Skia that the state of the underlying graphics API was changed
    /// behind its back.
    fn reset_context(&self);

    /// Limits the bytes of GPU memory the context caches.
    fn set_resource_cache_limit(&self, max_resource_bytes: i64);

    /// Copies the contents of a GPU surface of this context into a raster
    /// image.
    fn snapshot_to_raster(&self, surface: &mut Surface) -> Option<Image>;

    /// The form of `image` that canvases of this context draw.
    ///
    /// `mipmapped` tells that the image is going to be sampled with
    /// mipmaps (see [`needs_mipmaps`]).
    ///
    /// A context that uploads raster images by itself when they are drawn
    /// (Ganesh) returns the image as it is, which is the default. A context
    /// that draws only images living on the GPU (Graphite) returns a
    /// texture-backed image of the same contents, uploading it the first
    /// time and reusing the texture while the image is alive. When the
    /// image cannot be uploaded it is returned as it is.
    fn drawable_image(&self, image: &Image, mipmapped: bool) -> Image {
        let _ = mipmapped;
        image.clone()
    }

    /// The pixels of a surface of this context for a canvas of the same context that draws them at once: the image may
    /// show what is drawn on the surface afterwards. By default a snapshot, which a context that copies the pixels
    /// only when the surface is drawn on again gives without a copy (Ganesh). A context whose snapshots are copies
    /// gives the texture of the surface itself (Graphite).
    #[doc(hidden)]
    fn image_of_surface(&self, surface: &mut Surface) -> Image {
        surface.image_snapshot()
    }

    /// Resolves a GPU-cached texture for `(cache_id, token)` without invoking `materialize` on a
    /// cache hit. Returns `(image, freshly_uploaded_to_gpu)` so callers can safely release CPU
    /// pixel buffers only after an actual GPU upload and never on software Raster contexts.
    #[doc(hidden)]
    fn drawable_image_with_token(
        &self,
        _cache_id: u32,
        _token: &std::sync::Arc<()>,
        mipmapped: bool,
        materialize: &mut dyn FnMut() -> Image,
    ) -> (Image, bool) {
        let image = materialize();
        let drawn = self.drawable_image(&image, mipmapped);
        (drawn, false)
    }

    /// Tells the context that the frame being drawn draws what only the
    /// thread and the recorder of the context draw as upstream draws it: an
    /// image filter (it reads around the pixels it writes), a lease of the
    /// Skia API (what the client draws belongs to the recorder the lease
    /// hands out), a frame of a GPU producer (its storage is held until the
    /// next flush of the context only). A drawing that renders into a
    /// texture it draws again in later frames belongs here too.
    ///
    /// Nothing by default. A context whose frame layers can be drawn by
    /// other threads (Graphite on Metal, `graphite/pipelined_layer.rs`)
    /// counts the calls, and a layer with such draws is drawn directly.
    fn note_direct_only_draw(&self) {}

    /// How many frames are being drawn on surfaces of the context, kept by `OpenFrame`. `None`, the default: the
    /// context does not know, and what is drawn on a surface is sent when its drawing ends.
    #[doc(hidden)]
    fn open_frames(&self) -> Option<&Cell<usize>> {
        None
    }

    /// Tells the context of an effect in SkSL that is drawn with it next, or recorded for it: with each draw, before
    /// the shader, the blender or the filter of the effect gets to a canvas.
    ///
    /// Nothing by default. Graphite keeps the code of the effects of a context in one place, which the threads that
    /// compile its pipelines read; an effect that is new to the context is added here, while none of them does.
    #[doc(hidden)]
    fn effect_comes(&self, _effect: &RuntimeEffect) {}

    /// As long as the answer lives, no pipeline compiles, and whoever draws with the context may bring effects nobody
    /// told it of ([`effect_comes`](Self::effect_comes)): the client of a lease. Where pipelines compile at the
    /// moment, it waits for those, or answers `None` when it is not to wait.
    ///
    /// By default there is nothing to wait for.
    #[doc(hidden)]
    fn undisturbed(&self, _waits: bool) -> Option<Undisturbed> {
        Some(Undisturbed::default())
    }

    /// Whether the GPU device behind the context was lost.
    fn is_lost(&self) -> bool;

    /// Begins a prewarm of GPU pipelines off the frames (#437): a context
    /// whose surfaces record into a recorder of their own, and what compiles
    /// the pipelines of what was drawn on them away from the thread that
    /// renders. `None`, the default, when the context has no such recorder:
    /// a prewarm then draws with the context of the frames, whose flush
    /// compiles the programs on the render thread (Ganesh).
    fn begin_prewarm(&self) -> Option<SkiaPrewarm> {
        None
    }

    /// Lets a GPU implementation recover its concrete context type.
    fn as_any(&self) -> &dyn Any;

    /// Trims GPU caches and purgeable resources at `level`.
    fn trim_memory(&self, _level: ferroui_rendering_contracts::platform::MemoryTrimLevel) {}
}

/// What [`ISkiaGrContext::undisturbed`] answers, on the thread that asked.
#[doc(hidden)]
#[derive(Default)]
pub struct Undisturbed(#[allow(dead_code)] Option<Box<dyn Any>>);

impl Undisturbed {
    /// It lasts as long as `held` is kept.
    pub fn with(held: impl Any) -> Self {
        Self(Some(Box::new(held)))
    }
}

/// A frame that is being drawn on a surface of a context, from the beginning of its drawing to its end.
///
/// What is drawn on a further surface meanwhile is drawn for that frame, which reads it: it goes to the GPU with the
/// work of the frame ([`flush_standalone`]), in the order it was recorded in, and not in a submission of its own.
pub(crate) struct OpenFrame(Rc<dyn ISkiaGrContext>);

impl OpenFrame {
    pub(crate) fn on(gr_context: Rc<dyn ISkiaGrContext>) -> Self {
        if let Some(open) = gr_context.open_frames() {
            open.set(open.get() + 1);
        }
        Self(gr_context)
    }
}

impl Drop for OpenFrame {
    fn drop(&mut self) {
        if let Some(open) = self.0.open_frames() {
            open.set(open.get() - 1);
        }
    }
}

/// Sends what was drawn on a surface that no window shows to the GPU, so that what only that drawing needed is
/// given back at once: unless it was drawn for a frame that is still open, whose own end sends it ([`OpenFrame`]).
pub(crate) fn flush_standalone(gpu: &dyn ISkiaGpu) {
    let Some(gr_context) = gpu.try_get_gr_context() else { return };
    if gr_context.value().open_frames().is_none_or(|open| open.get() == 0) {
        gr_context.value().flush();
    }
    gr_context.dispose();
}

/// A prewarm of GPU pipelines on a recorder of its own; see
/// [`ISkiaGrContext::begin_prewarm`].
pub struct SkiaPrewarm {
    /// The context to draw the prewarm with: its surfaces record into the
    /// recorder of the prewarm, and it uploads the images drawn to it.
    pub gr_context: Rc<dyn ISkiaGrContext>,
    /// Compiles the pipelines of what was drawn, once the surfaces of the
    /// prewarm are released; the context records nothing afterwards.
    pub finish: Box<dyn FnOnce()>,
}

/// The form of `image` that a canvas drawing with `gr_context` draws; see
/// [`ISkiaGrContext::drawable_image`]. Without a GPU context the canvas is
/// a raster one and draws the image as it is.
pub fn drawable_image(
    gr_context: Option<&dyn ISkiaGrContext>,
    image: Image,
    mipmapped: bool,
) -> Image {
    match gr_context {
        Some(gr_context) => gr_context.drawable_image(&image, mipmapped),
        None => image,
    }
}

/// Whether sampling an image with `sampling_options` reads its mipmaps.
pub fn needs_mipmaps(sampling_options: &SamplingOptions) -> bool {
    !sampling_options.use_cubic && sampling_options.mipmap != MipmapMode::None
}
#[doc(hidden)]
pub fn next_frame_context_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |id| id.checked_add(1),
    )
    .expect("frame context identity exhausted")
}

/// Bounded ring of recently disposed Skia image unique IDs so every active GPU context can evict
/// retired image textures deterministically on the very next flush without polling every entry.
struct RetiredImageLog {
    entries: std::collections::VecDeque<(u64, u32)>,
}

const MAX_RETIRED_IMAGE_LOG: usize = 4096;

static RETIRED_IMAGE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RETIRED_IMAGE_LOG: std::sync::OnceLock<std::sync::Mutex<RetiredImageLog>> = std::sync::OnceLock::new();

fn retired_log() -> &'static std::sync::Mutex<RetiredImageLog> {
    RETIRED_IMAGE_LOG.get_or_init(|| {
        std::sync::Mutex::new(RetiredImageLog {
            entries: std::collections::VecDeque::with_capacity(256),
        })
    })
}

/// Records that a Skia `Image` with `unique_id` was released by its owning bitmap.
#[doc(hidden)]
pub fn retire_image_id(unique_id: u32) {
    if unique_id == 0 {
        return;
    }
    let generation = RETIRED_IMAGE_GEN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    let mut log = retired_log()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if log.entries.len() >= MAX_RETIRED_IMAGE_LOG {
        log.entries.pop_front();
    }
    log.entries.push_back((generation, unique_id));
}

/// Current monotonic retirement generation; cheap atomic check for contexts with no new retirements.
#[doc(hidden)]
pub fn retired_image_generation() -> u64 {
    RETIRED_IMAGE_GEN.load(std::sync::atomic::Ordering::Acquire)
}

/// Collects image unique IDs retired since `last_seen_generation`, advancing it to the latest
/// generation. Returns `true` if the log overflowed past `last_seen_generation` and the caller
/// should perform a full liveness sweep.
#[doc(hidden)]
pub fn collect_retired_image_ids(last_seen_generation: &mut u64, out: &mut Vec<u32>) -> bool {
    let current = retired_image_generation();
    if current == *last_seen_generation {
        return false;
    }
    let log = retired_log()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let overflowed = log
        .entries
        .front()
        .is_some_and(|(oldest_gen, _)| *oldest_gen > *last_seen_generation + 1);
    if !overflowed {
        for &(generation, id) in &log.entries {
            if generation > *last_seen_generation {
                out.push(id);
            }
        }
    }
    *last_seen_generation = current;
    overflowed
}
