//! The places of native views below the surface, under a group (#2672,
//! docs/porting/regions-and-overlays.md, section 5).
//!
//! A native view below the surface of its window shows where the scene takes away what it drew
//! before (`ICustomDrawOperation::place_below_surface`). In a group (an opacity, a mask, an
//! effect, a cache) the place is taken out of the group alone, and what is below the group would
//! show in it. So each group takes it out of what is below itself as well, by its strength,
//! before it begins: at half of its opacity the view shows through half of what is there.

use super::ServerCompositionVisual;
use crate::drawing::{may_have_places_below_surface, RenderDataResource, ServerCompositionRenderData};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::Color;
use crate::platform::{IDrawingContextImpl, LtrbRect};
use crate::server::ServerCompositionDrawListVisual;
use crate::{Matrix, Rect};
use std::rc::Rc;

/// A place below a visual.
struct Place {
    /// The visuals from the one that was asked about to the one that draws the place.
    way: Vec<Rc<ServerCompositionVisual>>,
    /// The place in the last of them.
    rect: Rect,
}

/// Takes the places in `visual` out of what is drawn so far, before a group of its opacity is opened around it and its clips.
/// `own` is the transform of its space; the canvas keeps the one it has.
pub(super) fn open_below_opacity(visual: &Rc<ServerCompositionVisual>, canvas: &mut dyn IDrawingContextImpl, own: Matrix) {
    if may_have_places_below_surface() {
        open(visual, canvas, own, f64::from(visual.opacity()), true);
    }
}

/// The same before a group within its clips is opened, where the canvas has the transform of its space: for a mask, an effect or
/// a cache. What such a group makes of the place is not known, and it is taken as if it let all of the view through.
pub(crate) fn open_below_group(visual: &ServerCompositionVisual, canvas: &mut dyn IDrawingContextImpl) {
    if may_have_places_below_surface() {
        if let Some(visual) = visual.weak().upgrade() {
            let own = canvas.transform();
            open(&visual, canvas, own, 1.0, false);
        }
    }
}

fn open(
    visual: &Rc<ServerCompositionVisual>,
    canvas: &mut dyn IDrawingContextImpl,
    own: Matrix,
    strength: f64,
    with_clips: bool,
) {
    let mut places = Vec::new();
    find(visual, &mut Vec::new(), &mut places);
    if places.is_empty() {
        return;
    }
    let transform = canvas.transform();
    for place in &places {
        // The groups in between let some of the view through too.
        let inner = place.way[1..].iter().map(|visual| f64::from(visual.opacity())).product();
        take_out(place, canvas, own, strength_below(strength, inner), with_clips);
    }
    canvas.set_transform(transform);
}

/// The places of `visual` and of what is below it, in the order of the walk.
fn find(visual: &Rc<ServerCompositionVisual>, way: &mut Vec<Rc<ServerCompositionVisual>>, places: &mut Vec<Place>) {
    way.push(visual.clone());
    if let Some(list) = visual.content.as_any().downcast_ref::<ServerCompositionDrawListVisual>() {
        let mut add = |data: &ServerCompositionRenderData, at: (f64, f64), clip: Option<LtrbRect>| {
            visit_places(data, &mut |rect| {
                let rect = LtrbRect::from_rect(rect.translate(crate::Vector::new(at.0, at.1)));
                let rect = clip.map_or(rect, |clip| rect.intersect_or_empty(clip));
                places.push(Place { way: way.clone(), rect: rect.to_rect() });
            });
        };
        if let Some(commands) = list.render_commands() {
            add(&commands, (0.0, 0.0), None);
        }
        if let Some(items) = list.draw_items() {
            items.visit_in(0..items.count(), LtrbRect::INFINITE, &mut |item| {
                add(item.data, item.at, item.clip);
                true
            });
        }
    }
    if let Some(children) = visual.children() {
        for child in children.list().iter() {
            if child.visible() && child.opacity() > 0.0 && child.transformed_sub_tree_bounds.get().is_some() {
                find(child, way, places);
            }
        }
    }
    way.pop();
}

fn visit_places(data: &ServerCompositionRenderData, visit: &mut dyn FnMut(Rect)) {
    data.with_stream(|stream| {
        for resource in stream.resources_table().iter() {
            if let RenderDataResource::CustomDrawOperation(operation) = resource {
                if let Some(place) = operation.place_below_surface() {
                    visit(place);
                }
            }
        }
    });
}

/// How much is taken away below a group of the strength `outer`, when `inner` of the view shows
/// through the groups in it.
///
/// Of what is below, `1 - outer * (1 - inner)` comes through the group at the place. The view is
/// to have `outer * inner` of the picture, and has what was taken away of that.
fn strength_below(outer: f64, inner: f64) -> f64 {
    let through = 1.0 - outer * (1.0 - inner);
    if through <= 0.0 {
        return 0.0;
    }
    (outer * inner / through).clamp(0.0, 1.0)
}

fn take_out(place: &Place, canvas: &mut dyn IDrawingContextImpl, own: Matrix, strength: f64, with_clips: bool) {
    let alpha = (strength * 255.0).round() as u8;
    if alpha == 0 || !(place.rect.width > 0.0 && place.rect.height > 0.0) {
        return;
    }
    // The clips of the first visual are on the canvas already when the group is within them.
    let clipped = if with_clips { &place.way[..] } else { &place.way[1..] };
    let mut world = own;
    canvas.set_transform(world);
    if with_clips {
        push_clips(&place.way[0], canvas);
    }
    for visual in &place.way[1..] {
        if let Some(transform) = visual.own_transform.get() {
            world = transform * world;
            canvas.set_transform(world);
        }
        push_clips(visual, canvas);
    }
    canvas.push_clip(place.rect);
    if alpha == u8::MAX {
        canvas.clear(Color::from_argb(0, 0, 0, 0));
    } else {
        canvas.draw_color(Color::from_argb(alpha, 0, 0, 0), BitmapBlendingMode::DestinationOut);
    }
    canvas.pop_clip();
    for visual in clipped.iter().rev() {
        pop_clips(visual, canvas);
    }
}

/// The clips of `visual` as the walk pushes them, in its space.
fn push_clips(visual: &Rc<ServerCompositionVisual>, canvas: &mut dyn IDrawingContextImpl) {
    if visual.clip_to_bounds() {
        visual.content.push_clip_to_bounds(visual, canvas);
    }
    if let Some(clip) = visual.clip() {
        canvas.push_geometry_clip(&*clip);
    }
    if let Some(shape) = visual.composition_clip_shape() {
        shape.push(canvas);
    }
}

fn pop_clips(visual: &Rc<ServerCompositionVisual>, canvas: &mut dyn IDrawingContextImpl) {
    if let Some(shape) = visual.composition_clip_shape() {
        shape.pop(canvas);
    }
    if visual.clip().is_some() {
        canvas.pop_geometry_clip();
    }
    if visual.clip_to_bounds() {
        canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::strength_below;

    /// However strong the groups are, the view has the share of the picture that they show of it, and what is below the outer
    /// one has the share that it lets through.
    #[test]
    fn the_view_has_what_the_groups_around_it_show_of_it() {
        let strengths = [0.0, 0.1, 0.25, 0.5, 0.85, 0.999, 1.0];
        for (outer, inner) in strengths.into_iter().flat_map(|outer| strengths.map(|inner| (outer, inner))) {
            let taken = strength_below(outer, inner);
            assert!((0.0..=1.0).contains(&taken));
            // What comes through the group at the place, and how it is divided.
            let through = 1.0 - outer * (1.0 - inner);
            assert!((through * taken - outer * inner).abs() < 1e-12, "{outer} {inner}");
            assert!((through * (1.0 - taken) - (1.0 - outer)).abs() < 1e-12, "{outer} {inner}");
        }
    }
}
