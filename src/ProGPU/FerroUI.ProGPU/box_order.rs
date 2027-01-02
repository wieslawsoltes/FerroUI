//! Keeps the drawing order of boxes that overlap.
//!
//! The engine sorts the draws of a pass into levels, and draws that share a program and a
//! level keep their order. Then it takes the boxes that fit its merged draw of boxes and text
//! out of their level and draws them first, also where they lie over a box of the same level
//! that does not fit: one that is scaled and rounded, turned, has different radii, or has a
//! color between two bytes. A box drawn over such a box therefore is made one that does not
//! fit either, by a shear too small to move a pixel.

use progpu_native_sys::progpu::*;

/// A shear that is not zero and moves nothing.
const MARK: f32 = 1.0e-20;

/// The areas kept apart; past these, the last one grows.
const MAX_AREAS: usize = 32;

/// How a draw of boxes takes part in the merged draw of the engine.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxFit {
    /// Another program draws it, so the engine orders it.
    Other,
    /// It can be merged.
    Merges,
    /// A box of it can not be merged, so the draw is not.
    Stays,
}

/// Whether the color is one of bytes, by the tolerance of the engine.
fn of_bytes(color: &progpu_native_color, opacity: f32) -> bool {
    [color.r, color.g, color.b, color.a * opacity].iter().all(|channel| {
        let scaled = channel * 255.0;
        (scaled - scaled.round()).abs() <= 0.009
    })
}

fn box_merges(transform: &progpu_native_affine_2d, plain: bool, brush: &progpu_native_scene_brush) -> bool {
    transform.m12 == 0.0
        && transform.m21 == 0.0
        && transform.m11 > 0.0
        && transform.m22 > 0.0
        && (plain || (transform.m11 == 1.0 && transform.m22 == 1.0))
        && of_bytes(&brush.colors[0], brush.opacity)
}

/// The fit of a draw: what `merges` says of each of its boxes with the solid brush of the box.
fn fit_of<'a, T: 'a>(
    boxes: impl ExactSizeIterator<Item = &'a T>,
    brush_indices: &[u32],
    brushes: &[progpu_native_scene_brush],
    merges: impl Fn(&T, &progpu_native_scene_brush) -> Option<bool>,
) -> BoxFit {
    if boxes.len() != brush_indices.len() {
        return BoxFit::Other;
    }
    let mut fit = BoxFit::Merges;
    for (shape, index) in boxes.zip(brush_indices) {
        let brush = brushes.get(*index as usize).filter(|brush| brush.type_ == PROGPU_NATIVE_SCENE_BRUSH_SOLID);
        match brush.and_then(|brush| merges(shape, brush)) {
            None => return BoxFit::Other,
            Some(false) => fit = BoxFit::Stays,
            Some(true) => {}
        }
    }
    fit
}

/// The fit of rectangles, rounded rectangles, ellipses and shadows.
pub(crate) fn fit_of_analytic(
    primitives: &[progpu_native_analytic_primitive],
    brush_indices: &[u32],
    brushes: &[progpu_native_scene_brush],
) -> BoxFit {
    fit_of(primitives.iter(), brush_indices, brushes, |shape, brush| {
        (shape.flags & PROGPU_NATIVE_PRIMITIVE_FLAG_EDGE_ALIASED == 0)
            .then(|| box_merges(&shape.transform, shape.corner_radius == 0.0 && shape.stroke_thickness == 0.0, brush))
    })
}

/// The fit of geometry: rectangles with four radii are boxes.
pub(crate) fn fit_of_geometry(
    primitives: &[progpu_native_geometry_primitive],
    brush_indices: &[u32],
    brushes: &[progpu_native_scene_brush],
) -> BoxFit {
    fit_of(primitives.iter(), brush_indices, brushes, |shape, brush| {
        let is_box = shape.kind == PROGPU_NATIVE_GEOMETRY_ROUNDED_RECTANGLE && shape.flags & PROGPU_NATIVE_PRIMITIVE_FLAG_EDGE_ALIASED == 0;
        let radii = [shape.p2.x, shape.p2.y, shape.p3.x, shape.p3.y];
        let plain = radii == [0.0; 4] && shape.stroke_thickness == 0.0;
        is_box.then(|| radii.iter().all(|radius| *radius == radii[0]) && box_merges(&shape.transform, plain, brush))
    })
}

/// The areas of a scene with boxes that do not merge.
#[derive(Default)]
pub(crate) struct BoxOrder {
    areas: Vec<progpu_native_image_rect>,
}

impl BoxOrder {
    pub(crate) fn clear(&mut self) {
        self.areas.clear();
    }

    /// Takes the next draw of the scene and returns the shear it needs, if any. `bounds` is
    /// none for a draw whose state moves it.
    pub(crate) fn place(&mut self, fit: BoxFit, bounds: Option<progpu_native_image_rect>) -> Option<f32> {
        match fit {
            BoxFit::Other => None,
            BoxFit::Merges => {
                let over = match bounds {
                    Some(bounds) => self.areas.iter().any(|area| overlap(area, &bounds)),
                    None => !self.areas.is_empty(),
                };
                if over {
                    // What is drawn over it must stay over it in turn.
                    self.add(bounds);
                }
                over.then_some(MARK)
            }
            BoxFit::Stays => {
                self.add(bounds);
                None
            }
        }
    }

    fn add(&mut self, bounds: Option<progpu_native_image_rect>) {
        const FAR: f32 = 1.0e9;
        let bounds = bounds.unwrap_or(progpu_native_image_rect { x: -FAR, y: -FAR, width: 2.0 * FAR, height: 2.0 * FAR });
        if self.areas.iter().any(|area| contains(area, &bounds)) {
            return;
        }
        if self.areas.len() < MAX_AREAS {
            self.areas.push(bounds);
        } else if let Some(last) = self.areas.last_mut() {
            *last = union(last, &bounds);
        }
    }
}

/// Whether the two areas share a pixel, with the margin of their smooth edges.
fn overlap(a: &progpu_native_image_rect, b: &progpu_native_image_rect) -> bool {
    const MARGIN: f32 = 3.0;
    a.x < b.x + b.width + MARGIN && b.x < a.x + a.width + MARGIN && a.y < b.y + b.height + MARGIN && b.y < a.y + a.height + MARGIN
}

fn contains(a: &progpu_native_image_rect, b: &progpu_native_image_rect) -> bool {
    a.x <= b.x && a.y <= b.y && a.x + a.width >= b.x + b.width && a.y + a.height >= b.y + b.height
}

fn union(a: &progpu_native_image_rect, b: &progpu_native_image_rect) -> progpu_native_image_rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    progpu_native_image_rect { x, y, width: (a.x + a.width).max(b.x + b.width) - x, height: (a.y + a.height).max(b.y + b.height) - y }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, size: f32) -> Option<progpu_native_image_rect> {
        Some(progpu_native_image_rect { x, y, width: size, height: size })
    }

    #[test]
    fn only_boxes_over_one_that_stays_are_marked() {
        let mut order = BoxOrder::default();
        assert_eq!(None, order.place(BoxFit::Merges, area(0.0, 0.0, 50.0)));
        assert_eq!(None, order.place(BoxFit::Stays, area(0.0, 0.0, 50.0)));
        assert_eq!(None, order.place(BoxFit::Merges, area(60.0, 0.0, 50.0)));
        assert_eq!(None, order.place(BoxFit::Other, area(0.0, 0.0, 50.0)));
        assert_eq!(Some(MARK), order.place(BoxFit::Merges, area(40.0, 40.0, 50.0)));
        assert_eq!(Some(MARK), order.place(BoxFit::Merges, area(80.0, 80.0, 50.0)), "over the one marked before");
        order.clear();
        assert_eq!(None, order.place(BoxFit::Merges, area(0.0, 0.0, 50.0)));
    }

    #[test]
    fn a_draw_that_is_moved_by_its_state_counts_everywhere() {
        let mut order = BoxOrder::default();
        assert_eq!(None, order.place(BoxFit::Merges, None));
        assert_eq!(None, order.place(BoxFit::Stays, None));
        assert_eq!(Some(MARK), order.place(BoxFit::Merges, area(1000.0, 0.0, 1.0)));
    }

    #[test]
    fn many_areas_are_all_kept() {
        let mut order = BoxOrder::default();
        for index in 0..100 {
            assert_eq!(None, order.place(BoxFit::Stays, area(index as f32 * 20.0, 0.0, 5.0)));
        }
        assert!(order.areas.len() <= MAX_AREAS);
        for index in 0..100 {
            assert_eq!(Some(MARK), order.place(BoxFit::Merges, area(index as f32 * 20.0, 0.0, 5.0)), "{index}");
        }
    }

    #[test]
    fn a_color_between_two_bytes_does_not_merge() {
        let color = progpu_native_color { r: 1.0, g: 0.0, b: 128.0 / 255.0, a: 1.0 };
        assert!(of_bytes(&color, 1.0));
        assert!(!of_bytes(&color, 0.5));
    }
}
