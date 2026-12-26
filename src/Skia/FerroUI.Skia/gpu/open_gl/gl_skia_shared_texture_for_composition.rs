use ferroui_rendering_contracts::rendering::composition::ICompositionImportableSharedGpuContextImage;
use ferroui_rendering_contracts::utilities::ThreadBound;
use ferroui_rendering_contracts::PixelSize;
use ferroui_opengl::{ICompositionImportableOpenGlSharedTexture, IGlContext};
use std::any::Any;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

/// A texture of a context of the share group of the compositor, made for a
/// drawing surface of the compositor.
pub struct GlSkiaSharedTextureForComposition {
    context: ThreadBound<Rc<dyn IGlContext>>,
    share_group: Arc<()>,
    texture_id: AtomicI32,
    internal_format: i32,
    size: PixelSize,
}

impl GlSkiaSharedTextureForComposition {
    /// Describes the texture `texture_id` of `context`.
    pub fn new(
        context: Rc<dyn IGlContext>,
        texture_id: i32,
        internal_format: i32,
        size: PixelSize,
        share_group: Arc<()>,
    ) -> Self {
        Self {
            context: ThreadBound::new(context),
            share_group,
            texture_id: AtomicI32::new(texture_id),
            internal_format,
            size,
        }
    }

    /// The context the texture was made on.
    ///
    /// # Panics
    /// Panics on a thread other than the one that made the texture.
    pub fn context(&self) -> &Rc<dyn IGlContext> {
        self.context.get()
    }

    /// Whether the current thread is the one of the context the texture was
    /// made on.
    pub fn is_context_on_thread(&self) -> bool {
        self.context.is_on_thread()
    }

    /// What stands for the context of the Skia GPU the texture was made for.
    pub fn share_group(&self) -> &Arc<()> {
        &self.share_group
    }

    /// Deletes the texture with `context`, a context of the share group that
    /// belongs to the calling thread (`Dispose(IGlContext)`).
    ///
    /// Nothing is deleted with a context that cannot be made current: it is
    /// lost, and its textures with it.
    pub fn dispose_with(&self, context: &dyn IGlContext) {
        let texture_id = self.texture_id.swap(0, Ordering::SeqCst);
        if texture_id == 0 {
            return;
        }

        if let Ok(current) = context.try_ensure_current() {
            context.gl_interface().delete_texture(texture_id);
            current.dispose();
        }
    }
}

impl ICompositionImportableSharedGpuContextImage for GlSkiaSharedTextureForComposition {
    fn dispose(&self) {
        if self.context.is_on_thread() {
            self.dispose_with(&**self.context.get());
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl ICompositionImportableOpenGlSharedTexture for GlSkiaSharedTextureForComposition {
    fn texture_id(&self) -> i32 {
        self.texture_id.load(Ordering::SeqCst)
    }

    fn internal_format(&self) -> i32 {
        self.internal_format
    }

    fn size(&self) -> PixelSize {
        self.size
    }
}
