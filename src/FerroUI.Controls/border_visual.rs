use ferroui_base::platform::{IDrawingContextImpl, LtrbRect};
use ferroui_base::rendering::composition::server::{
    IServerVisualContent, OwnDrawing, ServerCompositionDrawListVisual, ServerCompositionVisual, ServerDrawItems,
    ServerVisualRenderContext,
};
use ferroui_base::rendering::composition::transport::{BatchStreamReader, BatchStreamWriter, IRegisterForSerialization};
use ferroui_base::rendering::composition::{CompositionDrawListVisual, Compositor, ICompositionDrawListVisualExtension};
use ferroui_base::{CornerRadius, Rect, RoundedRect, Visual};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// What the border visual adds to the UI-thread side of a draw list visual.
#[derive(Default)]
struct BorderVisualState {
    corner_radius: Cell<CornerRadius>,
    corner_radius_changed: Cell<bool>,
}

impl ICompositionDrawListVisualExtension for BorderVisualState {
    fn serialize_changes_core(&self, writer: &mut BatchStreamWriter<'_>) {
        writer.write(self.corner_radius_changed.get());
        if self.corner_radius_changed.get() {
            writer.write(self.corner_radius.get());
        }
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    // The border writes its corner radius whenever the property changes, in a tree or not
    // (`Border::on_property_changed`), a presenter whenever it is synchronized, as it is when it is back.
    fn follows_control_out_of_tree(&self) -> bool {
        true
    }

    // The server content hands out the items of the draw list visual it wraps: they are drawn
    // inside the rounded clip, as the child visuals are.
    fn holds_drawing_items(&self) -> bool {
        true
    }
}

/// The composition visual of a border: a draw list visual that clips to
/// its bounds with the corner radius of the border.
pub(crate) struct CompositionBorderVisual {
    visual: CompositionDrawListVisual,
    state: Rc<BorderVisualState>,
}

impl CompositionBorderVisual {
    pub(crate) fn new(compositor: &Rc<Compositor>, visual: &Visual) -> Self {
        let state = Rc::new(BorderVisualState::default());
        let visual = CompositionDrawListVisual::with_extension(
            compositor,
            visual,
            || Box::new(ServerBorderVisual::default()),
            state.clone(),
        );
        Self { visual, state }
    }

    /// Sets the corner radius of `visual`, when it is a border visual. For a control that makes
    /// one only when it needs it, and keeps no field for it.
    pub(crate) fn set_corner_radius_of(visual: &CompositionDrawListVisual, value: CornerRadius) {
        let state = visual.extension().and_then(|extension| extension.as_any());
        if let Some(state) = state.and_then(|state| state.downcast_ref::<BorderVisualState>()) {
            if state.corner_radius.get() != value {
                state.corner_radius_changed.set(true);
                state.corner_radius.set(value);
                visual.register_for_serialization();
            }
        }
    }

    /// The visual as the draw list visual it is.
    pub(crate) fn as_draw_list_visual(&self) -> &CompositionDrawListVisual {
        &self.visual
    }

    // The getter of the property upstream; nothing reads it yet.
    #[allow(dead_code)]
    pub(crate) fn corner_radius(&self) -> CornerRadius {
        self.state.corner_radius.get()
    }

    pub(crate) fn set_corner_radius(&self, value: CornerRadius) {
        if self.state.corner_radius.get() != value {
            self.state.corner_radius_changed.set(true);
            self.state.corner_radius.set(value);
            self.visual.register_for_serialization();
        }
    }
}

/// Server-side counterpart of the border visual.
#[derive(Default)]
pub(crate) struct ServerBorderVisual {
    draw_list: ServerCompositionDrawListVisual,
    corner_radius: Cell<CornerRadius>,
}

impl ServerBorderVisual {
    #[cfg(test)]
    pub(crate) fn corner_radius(&self) -> CornerRadius {
        self.corner_radius.get()
    }

    /// The draw list visual it is as long as it has no corners. It draws and cuts as one then, and the compositor does for it what it does for one: it moves
    /// its pixels when it is scrolled, and does not draw it again for another size (sections 9.131 and 9.152).
    fn without_corners(&self) -> Option<&ServerCompositionDrawListVisual> {
        (self.corner_radius.get() == CornerRadius::default()).then_some(&self.draw_list)
    }
}

impl IServerVisualContent for ServerBorderVisual {
    fn own_drawing(&self) -> OwnDrawing {
        self.without_corners().map_or(OwnDrawing::Unknown, |list| list.own_drawing())
    }

    fn draws_by_size(&self) -> bool {
        self.without_corners().is_none()
    }

    fn release_gpu_resources(&self) {
        self.draw_list.release_gpu_resources();
    }

    fn deserialize_changes_core(
        &self,
        visual: &ServerCompositionVisual,
        reader: &mut BatchStreamReader<'_>,
        committed_at: Duration,
    ) {
        self.draw_list.deserialize_changes_core(visual, reader, committed_at);
        if reader.read::<bool>() {
            // It is sent again with every later change of the visual.
            let corner_radius = reader.read::<CornerRadius>();
            if self.corner_radius.replace(corner_radius) != corner_radius {
                visual.clip_shape_changed();
            }
        }
    }

    fn compute_own_content_bounds(&self, visual: &ServerCompositionVisual) -> Option<LtrbRect> {
        self.draw_list.compute_own_content_bounds(visual)
    }

    fn draw_items(&self) -> Option<&ServerDrawItems> {
        self.draw_list.draw_items()
    }

    fn render_core(
        &self,
        visual: &ServerCompositionVisual,
        context: &mut ServerVisualRenderContext<'_>,
        current_transformed_clip: LtrbRect,
    ) {
        self.draw_list.render_core(visual, context, current_transformed_clip);
    }

    fn push_clip_to_bounds(&self, visual: &ServerCompositionVisual, canvas: &mut dyn IDrawingContextImpl) {
        let size = visual.size();
        let clip_rect = Rect::new(0.0, 0.0, size.x, size.y);
        if self.corner_radius.get() == CornerRadius::default() {
            canvas.push_clip(clip_rect);
        } else {
            canvas.push_clip_rounded(RoundedRect::from_corner_radius(clip_rect, self.corner_radius.get()));
        }
    }

    fn dependency_queued_invalidate(&self, visual: &ServerCompositionVisual) {
        self.draw_list.dependency_queued_invalidate(visual);
    }

    fn dispose(&self, visual: &ServerCompositionVisual) {
        self.draw_list.dispose(visual);
    }

    fn as_any(&self) -> &dyn Any {
        match self.without_corners() {
            Some(list) => list,
            None => self,
        }
    }
}
