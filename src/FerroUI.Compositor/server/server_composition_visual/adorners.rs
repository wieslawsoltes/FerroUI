//! Support for adorners is a rather invasive thing, so all the related code
//! is isolated in this file and prefixed with `adorner_helper_`.

use super::render::RenderContext;
use super::ServerCompositionVisual;
use crate::server::ServerPropertyValue;
use crate::transport::{BatchValue, BatchValueReader};
use crate::MatrixUtils;
use crate::{Matrix, Rect, Vector};
use std::rc::Rc;

/// Where in the adorned visual of a composition visual that what it follows is.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AdornedPlace {
    /// It is the adorned visual itself.
    #[default]
    Itself,
    /// It has no composition visual, and the adorned visual shows it: with its corner at `corner`, and cut by the visuals between the
    /// two that clip to their bounds, which have none either, to `seen`.
    Within { corner: Vector, seen: Option<Rect> },
    /// It is in no tree, and the adorner is not shown.
    Nowhere,
}

impl BatchValue for AdornedPlace {
    fn write_to(&self, out: &mut Vec<u8>) {
        match self {
            AdornedPlace::Itself => 0u8.write_to(out),
            AdornedPlace::Within { corner, seen } => {
                1u8.write_to(out);
                corner.write_to(out);
                seen.write_to(out);
            }
            AdornedPlace::Nowhere => 2u8.write_to(out),
        }
    }

    fn read_from(input: &mut BatchValueReader<'_>) -> Self {
        match u8::read_from(input) {
            0 => AdornedPlace::Itself,
            1 => AdornedPlace::Within { corner: Vector::read_from(input), seen: Option::read_from(input) },
            2 => AdornedPlace::Nowhere,
            value => panic!("the batch value stream holds {value}, which is no place of an adorned visual"),
        }
    }
}

impl ServerPropertyValue for AdornedPlace {
    fn differs(&self, other: &Self) -> bool {
        self != other
    }
}

const OP_POP_CLIP: i32 = 0;
const OP_POP_GEOMETRY_CLIP: i32 = 1;
const OP_STOP: i32 = 2;

impl ServerCompositionVisual {
    pub(super) fn adorner_helper_attached_to_root(&self) {
        if self.has_adorned_visual() {
            self.adorner_helper_enqueue_for_adorner_update();
        }
    }

    pub fn adorner_helper_enqueue_for_adorner_update(&self) {
        if self.att_helper.enqueued_for_adorner_update.get() {
            return;
        }
        if let (Some(compositor), Some(this)) = (self.compositor(), self.rc()) {
            compositor.enqueue_adorner_update(this);
            self.att_helper.enqueued_for_adorner_update.set(true);
        }
    }

    pub(super) fn on_adorned_visual_changing_core(&self) {
        if let Some(adorned) = self.adorned_visual() {
            adorned.att_helper_unsubscribe_from_act_notification(&self.adorned_visual_act_subscription_action());
        }
    }

    pub(super) fn on_adorned_visual_changed_core(&self) {
        if let Some(adorned) = self.adorned_visual() {
            adorned.att_helper_subscribe_to_act_notification(self.adorned_visual_act_subscription_action());
        }
        self.adorner_helper_enqueue_for_adorner_update();
    }

    fn adorner_layer_get_expected_shared_ancestor(adorner: &ServerCompositionVisual) -> Option<Rc<ServerCompositionVisual>> {
        // This is hardcoded to VisualLayerManager -> AdornerLayer -> adorner
        // Since AdornedVisual is a private API that's only supposed to be accessible from AdornerLayer
        // it's a safe assumption to make
        adorner.parent()?.parent()
    }

    pub fn update_adorner(&self) {
        self.att_helper.enqueued_for_adorner_update.set(false);
        let adorned = self.adorned_visual();
        if let (Some(adorned), true) = (&adorned, self.has_parent()) {
            // We ignore Visual's RenderTransform completely since it's set by AdornerLayer and can be out of sync
            // with compositor-driver animations
            let own_transform = MatrixUtils::compute_transform(
                self.size(),
                self.anchor_point(),
                self.center_point(),
                Matrix::IDENTITY,
                self.scale(),
                self.rotation_angle(),
                self.orientation(),
                self.offset() + self.translation(),
            );

            // Not upstream: what is followed may be a place in the adorned visual, which may be the shared ancestor then.
            let adorner_layer_to_adorned_visual =
                Self::adorner_layer_get_expected_shared_ancestor(self).and_then(|shared_ancestor| {
                    let of_adorned = || Self::compute_transform_from_ancestor(adorned, &shared_ancestor);
                    match self.adorned_place() {
                        AdornedPlace::Itself => of_adorned(),
                        AdornedPlace::Within { corner, .. } => {
                            let within = Matrix::create_translation(corner.x, corner.y);
                            if Rc::ptr_eq(adorned, &shared_ancestor) { Some(within) } else { Some(within * of_adorned()?) }
                        }
                        AdornedPlace::Nowhere => None,
                    }
                });
            // Nor is this: the layer may be anywhere in the shared ancestor, where what holds the layer has no composition visual.
            let layer_transform = self.parent().and_then(|layer| layer.own_transform.get());
            let adorner_layer_to_adorned_visual = match layer_transform {
                Some(layer) => adorner_layer_to_adorned_visual.and_then(|transform| Some(transform * layer.try_invert()?)),
                None => adorner_layer_to_adorned_visual,
            };
            match adorner_layer_to_adorned_visual {
                Some(transform) => {
                    self.set_own_transform(Some(own_transform.unwrap_or(Matrix::IDENTITY) * transform))
                }
                // Don't render, something is broken
                None => self.set_own_transform(Some(Matrix::new_3x3(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0))),
            }
        } else if self.has_parent_for_transform() {
            // The WinUI `ParentForTransform` (not from upstream).
            self.update_parent_for_transform();
        } else {
            self.set_own_transform(self.compute_own_transform_from_properties(self.transform_matrix()));
        }

        self.propagate_flags(true, true, false);
    }
}

impl RenderContext<'_> {
    fn adorner_layer_walk_adorner_parent_clip_recursive(&mut self, visual: Option<Rc<ServerCompositionVisual>>) -> bool {
        // AdornedVisual is a part of a different subtree, this is not supported
        let Some(visual) = visual else { return false };
        let is_layer = self.current_adorner_layer.as_ref().is_some_and(|layer| Rc::ptr_eq(layer, &visual));
        if !is_layer && !self.adorner_layer_walk_adorner_parent_clip_recursive(visual.parent()) {
            return false;
        }

        // Where the walk begins the transform is that of the shared ancestor.
        if let Some(own_transform) = visual.own_transform.get().filter(|_| !is_layer) {
            let transform = own_transform * self.canvas.transform();
            self.canvas.set_transform(transform);
        }

        if visual.clip_to_bounds() {
            let size = visual.size();
            self.canvas.push_clip(Rect::new(0.0, 0.0, size.x, size.y));
            if let Some(stack) = &mut self.adorner_pushed_clip_stack {
                stack.push(OP_POP_CLIP);
            }
        }

        if let Some(clip) = visual.clip() {
            self.canvas.push_geometry_clip(&*clip);
            if let Some(stack) = &mut self.adorner_pushed_clip_stack {
                stack.push(OP_POP_GEOMETRY_CLIP);
            }
        }

        true
    }

    fn skip_adorner_clip(&self, visual: &Rc<ServerCompositionVisual>) -> bool {
        !visual.adorner_is_clipped()
            || Rc::ptr_eq(visual, &self.root_visual)
            // Root visual is AdornerLayer
            || visual.parent().is_some_and(|parent| Rc::ptr_eq(&parent, &self.root_visual))
            || ServerCompositionVisual::adorner_layer_get_expected_shared_ancestor(visual).is_none()
    }

    pub(super) fn adorner_helper_render_pre_graph_push_adorner_clip(&mut self, visual: &Rc<ServerCompositionVisual>) {
        if self.skip_adorner_clip(visual) {
            return;
        }

        let pools = self.pools;
        self.adorner_pushed_clip_stack.get_or_insert_with(|| pools.int_stack_pool.rent()).push(OP_STOP);

        let original_transform = self.canvas.transform();
        let mut transform = original_transform;
        if let Some(own_transform) = visual.own_transform.get() {
            let Some(transform_to_adorner_layer) = own_transform.try_invert() else { return };
            transform = transform_to_adorner_layer * transform;
        }
        // And from the layer to the shared ancestor it is in.
        if let Some(layer_transform) = visual.parent().and_then(|layer| layer.own_transform.get()) {
            let Some(transform_to_ancestor) = layer_transform.try_invert() else { return };
            transform = transform_to_ancestor * transform;
        }

        self.canvas.set_transform(transform);

        self.current_adorner_layer = ServerCompositionVisual::adorner_layer_get_expected_shared_ancestor(visual);
        // Clip to ancestors of the adorned visual (e.g. an enclosing ScrollContentPresenter), not
        // the adorned visual's own ClipToBounds, so negative-margin adorners such as WinUI
        // FocusAdorners (Margin="-3") around TemplatedControls remain visible.
        match visual.adorned_place() {
            AdornedPlace::Within { seen, .. } => {
                // The adorned visual is an ancestor of what is adorned, and the ones between that clip have no visual here.
                let is_known = self.adorner_layer_walk_adorner_parent_clip_recursive(visual.adorned_visual());
                if let Some(seen) = seen.filter(|_| is_known) {
                    self.canvas.push_clip(seen);
                    if let Some(stack) = &mut self.adorner_pushed_clip_stack {
                        stack.push(OP_POP_CLIP);
                    }
                }
            }
            _ => {
                self.adorner_layer_walk_adorner_parent_clip_recursive(visual.adorned_visual().and_then(|adorned| adorned.parent()));
            }
        }

        self.canvas.set_transform(original_transform);
    }

    pub(super) fn adorner_helper_render_post_graph_push_adorner_clip(&mut self, visual: &Rc<ServerCompositionVisual>) {
        if self.skip_adorner_clip(visual) {
            return;
        }

        loop {
            let Some(op) = self.adorner_pushed_clip_stack.as_mut().and_then(Vec::pop) else { break };
            if op == OP_STOP {
                break;
            }
            if op == OP_POP_GEOMETRY_CLIP {
                self.canvas.pop_geometry_clip();
            } else if op == OP_POP_CLIP {
                self.canvas.pop_clip();
            }
        }
    }

    pub(super) fn adorner_helper_dispose(&mut self) {
        if let Some(stack) = self.adorner_pushed_clip_stack.take() {
            self.pools.int_stack_pool.return_stack(stack);
        }
    }
}
