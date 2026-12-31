//! The server-side counterpart of a XAML composition brush
//! ([`XamlCompositionBrushBase`](crate::media::XamlCompositionBrushBase),
//! winui-materials.md): it paints the composition brush the XAML brush set,
//! or its fallback colour.

use super::paint_composition_brush;
use crate::media::immutable::ImmutableSolidColorBrush;
use super::XamlBrushChanges;
use crate::media::{BoxShadows, Color};
use crate::platform::IDrawingContextImpl;
use crate::generated::{ServerCompositionSimpleBrushHooks, ServerCompositionSimpleBrushProps};
use crate::server::{
    impl_simple_server_render_resource, with_brush_light_ids, IServerObject, IServerPaintedBrush,
    IServerRenderResource, IServerRenderResourceObserver, ServerCompositor, SimpleServerRenderResource,
};
use crate::transport::BatchStreamReader;
use crate::{Rect, RoundedRect};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// The server-side counterpart of a XAML composition brush.
pub struct ServerXamlCompositionBrush {
    base: SimpleServerRenderResource,
    this: Weak<ServerXamlCompositionBrush>,
    props: ServerCompositionSimpleBrushProps,
    fallback_color: Cell<Color>,
    composition_brush: RefCell<Option<Rc<dyn IServerObject>>>,
    light_target_ids: RefCell<Arc<[String]>>,
    needs_transparent_window: Cell<bool>,
    /// Set while the brush paints: a composition brush that paints this one
    /// is not painted inside itself.
    painting: Cell<bool>,
}

impl ServerXamlCompositionBrush {
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerXamlCompositionBrush> {
        crate::drawing::install_painted_brush_hooks();
        Rc::new_cyclic(|this: &Weak<ServerXamlCompositionBrush>| ServerXamlCompositionBrush {
            base: SimpleServerRenderResource::new(compositor, this.clone() as Weak<dyn IServerRenderResource>),
            this: this.clone(),
            props: ServerCompositionSimpleBrushProps::new(),
            fallback_color: Cell::new(Color::default()),
            composition_brush: RefCell::new(None),
            light_target_ids: RefCell::new(Arc::from(Vec::<String>::new())),
            needs_transparent_window: Cell::new(false),
            painting: Cell::new(false),
        })
    }

    pub fn is_disposed(&self) -> bool {
        self.base.is_disposed()
    }

    /// The brush properties (opacity, transforms).
    pub fn brush_props(&self) -> &ServerCompositionSimpleBrushProps {
        &self.props
    }

    /// The fallback colour of the XAML brush.
    pub fn fallback_color(&self) -> Color {
        self.fallback_color.get()
    }

    /// The composition brush the XAML brush paints with.
    pub fn composition_brush(&self) -> Option<Rc<dyn IServerObject>> {
        self.composition_brush.borrow().clone()
    }

    /// The ids of the XAML lights that target the brush.
    pub fn light_target_ids(&self) -> Arc<[String]> {
        self.light_target_ids.borrow().clone()
    }

    fn observer(&self) -> Option<Rc<dyn IServerRenderResourceObserver>> {
        self.this.upgrade().map(|this| this as Rc<dyn IServerRenderResourceObserver>)
    }

    /// Paints over `rect`: the composition brush, with the light ids of the
    /// brush offered to the scene lighting it draws, or the fallback colour.
    pub fn paint(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        let opacity = self.props.opacity();
        if opacity <= 0.0 || rect.width <= 0.0 || rect.height <= 0.0 || self.painting.replace(true) {
            return;
        }
        if opacity < 1.0 {
            canvas.push_opacity(opacity, Some(rect));
        }
        // A brush that shows what is behind the window, in a window the
        // platform shows nothing behind: the fallback colour.
        let window_is_opaque = self.needs_transparent_window.get()
            && crate::server::painting_visual()
                .and_then(|visual| visual.root())
                .is_none_or(|target| {
                    target.transparency_level() == crate::CompositionTransparencyLevel::None
                });
        let painted = match self.composition_brush().filter(|_| !window_is_opaque) {
            Some(brush) => {
                let ids = self.light_target_ids();
                with_brush_light_ids(ids, || {
                    if let Some(effect) = brush.as_any().downcast_ref::<super::ServerCompositionEffectBrush>() {
                        effect.try_paint(canvas, rect)
                    } else {
                        paint_composition_brush(canvas, &brush, rect);
                        true
                    }
                })
            }
            None => false,
        };
        if !painted {
            let color = self.fallback_color();
            if color.a > 0 {
                let brush = ImmutableSolidColorBrush::new(color);
                canvas.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(rect), &BoxShadows::default());
            }
        }
        if opacity < 1.0 {
            canvas.pop_opacity();
        }
        self.painting.set(false);
    }

    fn set_composition_brush(&self, brush: Option<Rc<dyn IServerObject>>) {
        let old = std::mem::replace(&mut *self.composition_brush.borrow_mut(), brush);
        let Some(observer) = self.observer() else { return };
        if let Some(old) = old.and_then(|old| old.as_render_resource()) {
            old.remove_observer(&observer);
        }
        if let Some(new) = self.composition_brush().and_then(|new| new.as_render_resource()) {
            new.add_observer(&observer);
        }
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&self, brush: Option<Rc<dyn IServerObject>>, fallback: Color) {
        self.props.set_opacity(self, 1.0);
        self.fallback_color.set(fallback);
        self.set_composition_brush(brush);
    }
}

impl_simple_server_render_resource!(ServerXamlCompositionBrush, base);

impl ServerCompositionSimpleBrushHooks for ServerXamlCompositionBrush {}

impl IServerPaintedBrush for ServerXamlCompositionBrush {
    fn paint_composition_brush(&self, canvas: &mut dyn IDrawingContextImpl, rect: Rect) {
        self.paint(canvas, rect);
    }

    fn can_isolate_painted_brush(&self, depth: usize) -> bool {
        // Keep the graph's single-image opacity path for translucent
        // wrappers, even on contexts that flatten ordinary opacity.
        self.brush_props().opacity() == 1.0
            && self
                .composition_brush()
                .is_some_and(|brush| crate::drawing::can_isolate_brush(&brush, depth + 1))
    }
}

impl IServerObject for ServerXamlCompositionBrush {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
        let Some(changes) = reader.read_value::<XamlBrushChanges>() else { return };
        self.fallback_color.set(changes.fallback_color);
        self.needs_transparent_window.set(changes.needs_transparent_window);
        *self.light_target_ids.borrow_mut() = Arc::from(changes.light_target_ids);
        let compositor = self.base.compositor();
        let brush = changes.composition_brush.and_then(|id| compositor.as_ref().and_then(|compositor| compositor.get_object(id)));
        self.set_composition_brush(brush);
    }

    fn values_invalidated(&self) {
        self.base.core().invalidated(self);
    }

    fn dispose(&self) {
        self.set_composition_brush(None);
        self.base.core().dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    /// The brush as the compositor paints it (a XAML brush is painted by the compositor, not
    /// handed to the drawing context), so it can also be the brush of a pen: the border brush
    /// of a Reveal border.
    fn as_brush(self: Rc<Self>) -> Option<Rc<dyn crate::media::IBrush>> {
        let object: Rc<dyn IServerObject> = self;
        crate::drawing::painted_brush_of(&object)
    }

    fn as_painted_brush(&self) -> Option<&dyn IServerPaintedBrush> {
        Some(self)
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}
