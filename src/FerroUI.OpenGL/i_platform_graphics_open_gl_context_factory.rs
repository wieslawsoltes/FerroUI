use crate::{GlVersion, IGlContext, OpenGlError};
use std::rc::Rc;

/// Creates OpenGL contexts for a platform.
pub trait IPlatformGraphicsOpenGlContextFactory {
    /// Creates a context of the first of `versions` the platform supports,
    /// or of the platform's default version when `versions` is `None`.
    fn create_context(&self, versions: Option<&[GlVersion]>) -> Rc<dyn IGlContext>;

    /// [`create_context`](Self::create_context) that fails, instead of panicking, when the
    /// platform supports none of `versions` or the context cannot be created. The default asks
    /// `create_context`; the factories that can fail override it.
    #[doc(hidden)]
    fn try_create_context(&self, versions: Option<&[GlVersion]>) -> Result<Rc<dyn IGlContext>, OpenGlError> {
        Ok(self.create_context(versions))
    }
}
