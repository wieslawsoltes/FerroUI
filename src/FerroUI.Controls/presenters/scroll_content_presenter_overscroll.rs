//! The overscroll of a scroll content presenter (#1840): the content pulled or flung past an
//! edge by touch, shown as the platform does (`ScrollViewer.OverscrollEffect`) and returned with
//! the physics of the scroll viewer (`ScrollViewer.ScrollPhysics`). Not upstream
//! (docs/porting/native-os-integration.md, section 3.5; DEVIATIONS.md, Scrolling physics and
//! overscroll).
//!
//! Nothing here runs while the content is within its edges: the state exists from the first
//! pull past an edge to the end of the return, and the presenter asks for animation frames only
//! while an overscroll returns. The effects are composition transforms of the content (the
//! stretch scales it about the edge, the rubber band moves it) or a composition visual over it
//! (the glow), all drawn by the GPU.

use super::ScrollContentPresenter;
use crate::ScrollViewer;
use ferroui_base::input::{OverscrollEffect, OverscrollMotion, ScrollGestureEventArgs, ScrollPhysics};
use ferroui_base::media::{Color, MediaContext};
use ferroui_base::platform::IPlatformSettings;
use ferroui_base::rendering::composition::{CompositionVisual, ElementComposition, ShapeVisual};
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, Size, Vector};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The overscroll along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct OverscrollAxis {
    /// The edge past which the content is: -1 the start (top or left), 1 the end, 0 none.
    pub(crate) edge: f64,
    /// The pulled distance of the contact past the edge, before the resistance.
    pub(crate) pull: f64,
    /// The overscroll shown: its distance and velocity.
    pub(crate) motion: OverscrollMotion,
}

/// The overscroll of a presenter, from the first pull or absorbed fling to the end of the return.
pub(crate) struct Overscroll {
    physics: Rc<dyn ScrollPhysics>,
    pub(crate) effect: OverscrollEffect,
    /// Horizontal, then vertical.
    pub(crate) axes: [OverscrollAxis; 2],
    /// The scroll gesture whose contact pulls; `None` while the overscroll returns.
    pulling_gesture: Option<i32>,
    frame_requested: bool,
    last_frame: Option<Instant>,
    /// The glow over the content and the composition visual it is drawn in.
    glow: Option<Rc<CompositionVisual>>,
}

/// The share of the length of the edge that is the radius of the glow
/// (`EdgeEffect.RADIUS_FACTOR / sin(30 degrees)`).
const GLOW_RADIUS_FACTOR: f64 = 0.6 / 0.5;

fn component(vector: Vector, axis: usize) -> f64 {
    if axis == 0 {
        vector.x
    } else {
        vector.y
    }
}

fn length(size: Size, axis: usize) -> f64 {
    if axis == 0 {
        size.width
    } else {
        size.height
    }
}

impl ScrollContentPresenter {
    /// The edge effect of this presenter, `Platform` resolved.
    pub(crate) fn overscroll_effect(&self) -> OverscrollEffect {
        ScrollViewer::get_overscroll_effect(self).resolve()
    }

    /// The physics of the flings of this presenter: `None` for the standard inertia.
    pub(crate) fn fling_physics(&self) -> Option<Rc<dyn ScrollPhysics>> {
        let kind = ScrollViewer::get_scroll_physics(self).resolve();
        (kind != ferroui_base::input::ScrollPhysicsKind::Standard).then(|| kind.create_physics())
    }

    /// The overscroll of this presenter, for the tests.
    #[cfg(test)]
    pub(crate) fn overscroll_axes(&self) -> Option<[OverscrollAxis; 2]> {
        self.state.overscroll.borrow().as_ref().map(|overscroll| overscroll.axes)
    }

    /// Whether this presenter has an overscroll (pulled, absorbed or returning).
    #[inline]
    pub(crate) fn has_overscroll(&self) -> bool {
        self.state.overscroll.borrow().is_some()
    }

    /// A contact that moves back toward the content first takes back its pull: the part of
    /// `delta` (in offsets) that returns the overscroll is consumed, the rest is returned for the
    /// offset. A new contact catches a returning overscroll where it is. Returns the rest and
    /// whether anything was consumed.
    pub(crate) fn take_back_pull(&self, e: &ScrollGestureEventArgs, mut delta: Vector) -> (Vector, bool) {
        let viewport = self.viewport();
        let mut consumed = false;
        {
            let mut state = self.state.overscroll.borrow_mut();
            let Some(overscroll) = state.as_mut() else { return (delta, false) };
            if overscroll.pulling_gesture != Some(e.id()) {
                // Catch the returning overscroll (`EdgeEffect.onPullDistance` during a recede).
                overscroll.pulling_gesture = Some(e.id());
                for (axis, state) in overscroll.axes.iter_mut().enumerate() {
                    state.pull = overscroll.physics.overscroll_pull(state.motion.distance, length(viewport, axis));
                    state.motion.velocity = 0.0;
                }
            }
            for (axis, state) in overscroll.axes.iter_mut().enumerate() {
                let moved = component(delta, axis);
                if state.edge == 0.0 || moved == 0.0 || moved.signum() == state.edge {
                    continue;
                }
                let taken = moved.abs().min(state.pull);
                state.pull -= taken;
                let rest = moved + taken * state.edge;
                delta = if axis == 0 { delta.with_x(rest) } else { delta.with_y(rest) };
                state.motion = OverscrollMotion::at(overscroll.physics.overscroll_distance(state.pull, length(viewport, axis)));
                if state.pull <= 0.0 {
                    *state = OverscrollAxis::default();
                }
                consumed |= taken > 0.0;
            }
        }
        if consumed {
            self.end_overscroll_if_at_rest();
            self.update_overscroll_visual();
        }
        (delta, consumed)
    }

    /// The part of a scroll gesture the offsets could not take (`excess`, in offsets) goes past
    /// the edge: a contact pulls the content, a fling starts the overscroll at its velocity (the
    /// edge absorption). Returns whether a pull was taken, which handles the event.
    pub(crate) fn overscroll(&self, e: &ScrollGestureEventArgs, excess: Vector) -> bool {
        let effect = self.overscroll_effect();
        if effect == OverscrollEffect::None {
            return false;
        }
        let viewport = self.viewport();
        let mut pulled = false;
        let mut absorbed = false;
        for axis in 0..2 {
            let moved = component(excess, axis);
            if moved == 0.0 {
                continue;
            }
            let edge = moved.signum();
            // A scroll viewer around this one that can still scroll that way takes the gesture
            // when scrolling chains.
            if self.is_scroll_chaining_enabled() && self.ancestor_can_scroll(axis, edge) {
                continue;
            }
            let mut state = self.state.overscroll.borrow_mut();
            let overscroll = state.get_or_insert_with(|| {
                Box::new(Overscroll {
                    physics: self.overscroll_physics(),
                    effect,
                    axes: [OverscrollAxis::default(); 2],
                    pulling_gesture: None,
                    frame_requested: false,
                    last_frame: None,
                    glow: None,
                })
            });
            let state = &mut overscroll.axes[axis];
            if state.edge != 0.0 && state.edge != edge {
                *state = OverscrollAxis::default();
            }
            match e.inertia_velocity() {
                Some(velocity) => {
                    // `EdgeEffect.onAbsorb`: once, when the fling reaches the edge.
                    if state.motion.is_at_rest() {
                        state.edge = edge;
                        state.motion =
                            OverscrollMotion { distance: 0.0, velocity: overscroll.physics.absorb_velocity(component(velocity, axis)) };
                        absorbed = true;
                    }
                }
                None => {
                    if overscroll.pulling_gesture != Some(e.id()) {
                        overscroll.pulling_gesture = Some(e.id());
                        state.pull = overscroll.physics.overscroll_pull(state.motion.distance, length(viewport, axis));
                    }
                    state.edge = edge;
                    state.pull += moved.abs();
                    state.motion = OverscrollMotion::at(overscroll.physics.overscroll_distance(state.pull, length(viewport, axis)));
                    pulled = true;
                }
            }
        }
        if absorbed {
            if let Some(overscroll) = self.state.overscroll.borrow_mut().as_mut() {
                if overscroll.pulling_gesture.is_some_and(|id| id != e.id()) {
                    overscroll.pulling_gesture = None;
                }
            }
            self.request_overscroll_frame();
        }
        if pulled || absorbed {
            self.update_overscroll_visual();
        }
        pulled
    }

    /// The physics of the overscroll: that of the flings, the standard one without.
    fn overscroll_physics(&self) -> Rc<dyn ScrollPhysics> {
        self.fling_physics().unwrap_or_else(|| Rc::new(ferroui_base::input::StandardScrollPhysics))
    }

    /// Whether a scroll content presenter around this one can scroll along `axis` past the
    /// `edge` this one reached.
    fn ancestor_can_scroll(&self, axis: usize, edge: f64) -> bool {
        let mut current = self.find_ancestor_of_type::<ScrollContentPresenter>(false);
        while let Some(presenter) = current {
            let room = length(presenter.extent(), axis) - length(presenter.viewport(), axis);
            let offset = component(presenter.offset(), axis);
            if room > 0.0 && ((edge < 0.0 && offset > 0.0) || (edge > 0.0 && offset < room)) {
                return true;
            }
            current = presenter.find_ancestor_of_type::<ScrollContentPresenter>(false);
        }
        false
    }

    /// The contact is released (`ScrollGestureEnded`, `ScrollGestureInertiaStarting`): a pulled
    /// overscroll returns (`EdgeEffect.onRelease`).
    pub(crate) fn release_overscroll(&self) {
        let releasing = {
            let mut state = self.state.overscroll.borrow_mut();
            let Some(overscroll) = state.as_mut() else { return };
            overscroll.pulling_gesture.take().is_some()
        };
        if releasing {
            self.end_overscroll_if_at_rest();
            self.request_overscroll_frame();
        }
    }

    fn request_overscroll_frame(&self) {
        {
            let mut state = self.state.overscroll.borrow_mut();
            let Some(overscroll) = state.as_mut() else { return };
            if overscroll.frame_requested {
                return;
            }
            overscroll.frame_requested = true;
        }
        let weak = self.to_ref().downgrade();
        MediaContext::instance().request_animation_frame(move |_| {
            if let Some(this) = weak.upgrade() {
                this.overscroll_frame();
            }
        });
    }

    fn overscroll_frame(&self) {
        let frame = {
            let mut state = self.state.overscroll.borrow_mut();
            let Some(overscroll) = state.as_mut() else { return };
            overscroll.frame_requested = false;
            let now = Instant::now();
            let frame = overscroll.last_frame.map_or(Duration::from_millis(16), |last| now.saturating_duration_since(last));
            overscroll.last_frame = Some(now);
            frame
        };
        if self.advance_overscroll(frame) {
            self.request_overscroll_frame();
        }
    }

    /// Moves a returning overscroll on by `frame`; returns whether it still moves. A pulled
    /// overscroll stays where the contact holds it.
    pub(crate) fn advance_overscroll(&self, frame: Duration) -> bool {
        let viewport = self.viewport();
        {
            let mut state = self.state.overscroll.borrow_mut();
            let Some(overscroll) = state.as_mut() else { return false };
            if overscroll.pulling_gesture.is_some() {
                // A fling absorbed on one axis while the contact holds the other is not possible;
                // a held overscroll does not move.
                overscroll.last_frame = None;
                return false;
            }
            for (axis, state) in overscroll.axes.iter_mut().enumerate() {
                if state.motion.is_at_rest() {
                    continue;
                }
                state.motion = overscroll.physics.overscroll_step(state.motion, frame, length(viewport, axis));
                if state.motion.is_at_rest() {
                    *state = OverscrollAxis::default();
                }
            }
        }
        let moving = !self.end_overscroll_if_at_rest();
        self.update_overscroll_visual();
        moving
    }

    /// Drops the overscroll when both axes are at the edge; returns whether it was dropped (or
    /// there was none).
    fn end_overscroll_if_at_rest(&self) -> bool {
        let ended = {
            let mut state = self.state.overscroll.borrow_mut();
            match state.as_ref() {
                None => return true,
                Some(overscroll) => {
                    // A contact that took its pull back holds nothing: a new pull starts over.
                    if overscroll.axes.iter().all(|axis| axis.motion.is_at_rest()) {
                        state.take()
                    } else {
                        None
                    }
                }
            }
        };
        match ended {
            Some(overscroll) => {
                self.remove_glow(overscroll.glow);
                self.update_overscroll_visual();
                true
            }
            None => false,
        }
    }

    /// Drops the overscroll at once (the content or the template changes).
    pub(crate) fn clear_overscroll(&self) {
        let overscroll = self.state.overscroll.borrow_mut().take();
        if let Some(overscroll) = overscroll {
            self.remove_glow(overscroll.glow);
            self.update_overscroll_visual();
        }
    }

    /// The transform of the content: the zoom, then the stretch or the rubber band.
    pub(crate) fn content_transform(&self) -> Option<Matrix> {
        let zoom = self.zoom_transform();
        let state = self.state.overscroll.borrow();
        let Some(overscroll) = state.as_ref() else { return zoom };
        let base = zoom.unwrap_or(Matrix::IDENTITY);
        let [x, y] = overscroll.axes;
        let transform = match overscroll.effect {
            OverscrollEffect::RubberBand => {
                base * Matrix::create_translation(-x.edge * x.motion.distance, -y.edge * y.motion.distance)
            }
            OverscrollEffect::Stretch => {
                let viewport = self.viewport();
                let position = self.child().map_or(Vector::default(), |child| Vector::from(child.bounds().position()));
                // The edge the content stretches from, in the coordinates of the content.
                let anchor = |axis: &OverscrollAxis, index: usize| {
                    let edge = if axis.edge > 0.0 { length(viewport, index) } else { 0.0 };
                    edge - component(position, index)
                };
                let (ax, ay) = (anchor(&x, 0), anchor(&y, 1));
                let sx = OverscrollEffect::stretch_scale(x.motion.distance, viewport.width);
                let sy = OverscrollEffect::stretch_scale(y.motion.distance, viewport.height);
                base * Matrix::create_translation(-ax, -ay)
                    * Matrix::create_scale(sx, sy)
                    * Matrix::create_translation(ax, ay)
            }
            _ => base,
        };
        (!transform.is_identity()).then_some(transform)
    }

    /// Shows the overscroll: the transform of the content, or the glow.
    fn update_overscroll_visual(&self) {
        if let Some(child) = self.child() {
            child.set_manipulation_transform(self.content_transform());
        }
        let is_glow = self.state.overscroll.borrow().as_ref().is_some_and(|o| o.effect == OverscrollEffect::Glow);
        if is_glow {
            self.update_glow();
        }
    }

    /// The glow of `EdgeEffect` before Android 12: a cap of a circle at each edge past which
    /// the content is, as wide as the edge, as tall as the pull makes it, with the opacity of
    /// the pull, in a composition visual over the content.
    fn update_glow(&self) {
        let Some(own) = ElementComposition::get_element_visual(self) else { return };
        let viewport = self.viewport();
        let axes = match self.state.overscroll.borrow().as_ref() {
            Some(overscroll) => overscroll.axes,
            None => return,
        };
        let existing = self.state.overscroll.borrow().as_ref().and_then(|overscroll| overscroll.glow.clone());
        let container = match existing {
            Some(container) => container,
            None => {
                // An element child visual the application set stays; the glow is then not shown.
                if ElementComposition::get_element_child_visual(self).is_some() {
                    return;
                }
                let container: Rc<CompositionVisual> = own.compositor().create_container_visual();
                ElementComposition::set_element_child_visual(self, Some(container.clone()));
                if let Some(overscroll) = self.state.overscroll.borrow_mut().as_mut() {
                    overscroll.glow = Some(container.clone());
                }
                container
            }
        };
        container.children().remove_all();
        let color = FerroLocator::current()
            .get_service::<dyn IPlatformSettings>()
            .map_or(Color::new(255, 0, 120, 215), |settings| settings.get_color_values().accent_color1());
        for (index, axis) in axes.iter().enumerate() {
            if axis.edge == 0.0 || axis.motion.distance <= 0.0 {
                continue;
            }
            let cross = length(viewport, 1 - index);
            let depth = length(viewport, index);
            let radius = cross * GLOW_RADIUS_FACTOR;
            let height = radius * (1.0 - (std::f64::consts::PI / 6.0).cos());
            if height <= 0.0 {
                continue;
            }
            let base_scale = (depth / height).min(1.0);
            let scale = OverscrollEffect::glow_scale(axis.motion.distance).min(1.0) * base_scale;
            let compositor = own.compositor();
            let shape_visual: ShapeVisual = compositor.create_shape_visual();
            shape_visual.set_size(Vector::new(cross, height));
            shape_visual.set_composition_clip(Some((*compositor.create_inset_clip()).clone()));
            let geometry = compositor.create_ellipse_geometry();
            geometry.set_center(Vector::new(cross / 2.0, height - radius));
            geometry.set_radius(Vector::new(radius, radius));
            let shape = compositor.create_sprite_shape_with_geometry(Some((*geometry).clone()));
            shape.set_fill_brush(Some((*compositor.create_color_brush_with_color(color)).clone()));
            shape_visual.shapes().append((*shape).clone());
            shape_visual.set_opacity(OverscrollEffect::glow_opacity(axis.motion.distance, depth) as f32);
            // The glow is drawn for the top edge and turned to its edge; it grows away from it.
            let matrix = match (index, axis.edge > 0.0) {
                (1, false) => Matrix::new(1.0, 0.0, 0.0, scale, 0.0, 0.0),
                (1, true) => Matrix::new(1.0, 0.0, 0.0, -scale, 0.0, depth),
                (0, false) => Matrix::new(0.0, 1.0, scale, 0.0, 0.0, 0.0),
                _ => Matrix::new(0.0, 1.0, -scale, 0.0, depth, 0.0),
            };
            shape_visual.set_transform_matrix(matrix);
            container.children().insert_at_top(shape_visual.visual().clone());
        }
    }

    fn remove_glow(&self, glow: Option<Rc<CompositionVisual>>) {
        let Some(glow) = glow else { return };
        if ElementComposition::get_element_child_visual(self).is_some_and(|child| Rc::ptr_eq(&child, &glow)) {
            ElementComposition::set_element_child_visual(self, None);
        }
    }
}
