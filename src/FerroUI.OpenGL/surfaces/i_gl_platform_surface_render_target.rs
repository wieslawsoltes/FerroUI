use super::IGlPlatformSurfaceRenderingSession;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_rendering_contracts::platform::{RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo, SurfaceOrientation};
use std::rc::Rc;

/// The render target of an OpenGL surface.
pub trait IGlPlatformSurfaceRenderTarget: IPlatformRenderSurfaceRenderTarget {
    /// Starts rendering a frame.
    fn begin_draw(&self, scene_info: &RenderTargetSceneInfo) -> Rc<dyn IGlPlatformSurfaceRenderingSession>;

    /// Starts rendering a frame, or says that the target is not ready or is
    /// corrupted: what the reference reports by throwing
    /// `RenderTargetNotReadyException` or `RenderTargetCorruptedException`
    /// out of `BeginDraw`, and its compositor catches. A renderer calls
    /// this member. A target that cannot report either keeps the default.
    fn try_begin_draw(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<Rc<dyn IGlPlatformSurfaceRenderingSession>, RenderTargetError> {
        Ok(self.begin_draw(scene_info))
    }

    /// The properties of the target the compositor needs (upstream 9b3e9c881b): mostly the
    /// rotation of a framebuffer mounted in another orientation than the scene, which the
    /// compositor applies when it draws its layer into the target. The default has none.
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties::default()
    }

    /// Whether the drawing contexts of this target answer `IPartialPresentationFeature`.
    fn supports_partial_presentation(&self) -> bool {
        false
    }

    /// The clockwise rotation the compositor applies when copying the scene into this target's
    /// framebuffer (upstream 9b3e9c881b).
    fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
        SurfaceOrientation::Rotation0
    }

    /// Releases the render target.
    fn dispose(&self);
}
