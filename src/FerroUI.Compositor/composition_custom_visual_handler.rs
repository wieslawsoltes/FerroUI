use super::server::ServerCompositionVisual;
use crate::media::ImmediateDrawingContext;
use crate::platform::LtrbRect;
use crate::{Matrix, Point, Rect, Vector};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The state upstream's abstract `CompositionCustomVisualHandler` keeps,
/// and its protected members: what a handler class embeds and returns from
/// [`ICompositionCustomVisualHandler::handler_base`].
///
/// The handler is created on the UI thread and used on the server only: it
/// is attached to the server-side custom visual when that visual is created.
#[derive(Default)]
pub struct CompositionCustomVisualHandler {
    host: RefCell<Option<Weak<ServerCompositionVisual>>>,
    in_render: Cell<bool>,
    current_transformed_clip: Cell<Rect>,
    current_transform: Cell<Matrix>,
}

/// The overridable members of a custom visual handler. A handler class
/// embeds a [`CompositionCustomVisualHandler`] and implements this trait.
pub trait ICompositionCustomVisualHandler: 'static {
    /// The embedded handler state.
    fn handler_base(&self) -> &CompositionCustomVisualHandler;

    /// A message sent with `CompositionCustomVisual::send_handler_message`.
    fn on_message(&self, _message: std::sync::Arc<dyn Any + Send + Sync>) {}

    fn on_animation_frame_update(&self) {}

    fn on_render(&self, drawing_context: &mut ImmediateDrawingContext<'_>);

    /// The bounds of what the handler draws; the effective size of the
    /// visual by default.
    fn get_render_bounds(&self) -> Rect {
        let size = self.handler_base().effective_size();
        Rect::new(0.0, 0.0, size.x, size.y)
    }
}

impl CompositionCustomVisualHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Renders through `handler`: the render APIs are available while the
    /// handler draws.
    pub(crate) fn render(
        handler: &dyn ICompositionCustomVisualHandler,
        drawing_context: &mut ImmediateDrawingContext<'_>,
        current_transformed_clip: Rect,
    ) {
        let base = handler.handler_base();
        base.in_render.set(true);
        base.current_transformed_clip.set(current_transformed_clip);
        base.current_transform.set(drawing_context.current_transform());
        struct Reset<'a>(&'a Cell<bool>);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _reset = Reset(&base.in_render);
        handler.on_render(drawing_context);
    }

    /// `VerifyAccess`: the handler must be attached, and its compositor
    /// must be rendering (`_host.Compositor.VerifyAccess()`). What it is of,
    /// or `None` where that was refused.
    fn verify_access(&self) -> Option<(Rc<ServerCompositionVisual>, Rc<super::server::ServerCompositor>)> {
        let Some(host) = self.host.borrow().as_ref().and_then(Weak::upgrade) else {
            crate::refuse!(State, return None, "Object is not yet attached to the compositor");
        };
        let compositor = super::server::ServerCompositor::verify_access_of(host.compositor().as_ref())?;
        Some((host, compositor))
    }

    /// Whether the handler draws now; refused where it does not.
    fn verify_in_render(&self) -> bool {
        if self.verify_access().is_none() {
            return false;
        }
        if !self.in_render.get() {
            crate::refuse!(State, return false, "This API is only available from OnRender");
        }
        true
    }

    /// The size of the visual.
    pub fn effective_size(&self) -> Vector {
        self.verify_access().map_or_else(Vector::default, |(host, _)| host.size())
    }

    /// The time of the server compositor.
    pub fn composition_now(&self) -> Duration {
        self.verify_access().map_or(Duration::ZERO, |(_, compositor)| compositor.server_now())
    }

    pub(crate) fn attach(&self, visual: Weak<ServerCompositionVisual>) {
        *self.host.borrow_mut() = Some(visual);
    }

    /// Asks for the visual to be redrawn.
    pub fn invalidate(&self) {
        if let Some((host, _)) = self.verify_access() {
            host.invalidate_content();
        }
    }

    /// Asks for an area of the visual to be redrawn.
    pub fn invalidate_rect(&self, rc: Rect) {
        if let Some((host, _)) = self.verify_access() {
            host.add_extra_dirty_rect(LtrbRect::from_rect(rc));
        }
    }

    /// Asks for [`ICompositionCustomVisualHandler::on_animation_frame_update`]
    /// to be called on the next frame.
    pub fn register_for_next_animation_frame_update(&self) {
        if let Some((host, _)) = self.verify_access() {
            super::server::ServerCompositionCustomVisual::handler_register_for_next_animation_frame_update(&host);
        }
    }

    /// Whether a point of the visual is inside the current clip.
    pub fn render_clip_contains(&self, pt: Point) -> bool {
        if !self.verify_in_render() {
            return false;
        }
        let pt = pt.transform(self.current_transform.get());
        self.current_transformed_clip.get().contains(pt)
    }

    /// Whether a rectangle of the visual intersects the current clip.
    pub fn render_clip_intersectes(&self, rc: Rect) -> bool {
        if !self.verify_in_render() {
            return false;
        }
        let rc = rc.transform_to_aabb(self.current_transform.get());
        self.current_transformed_clip.get().intersects(rc)
    }
}
