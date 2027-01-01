//! One shape made of several: their union, what they have in common, and so on.

use super::shapes::clean_up;
use super::{Editor, Selection};
use crate::model::{Shape, ShapeContent, ShapeLock};
use crate::render::LaidShape;
use ferroui_drawingml::fill::{Fill, RelativeInsets};
use ferroui_drawingml::geometry::{merge, GeometryDefinition, Merge, PathFill, ShapePath};
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_openxml::units::pixels_to_emu;
use std::sync::Arc;

/// Whether a shape has an area of its own.
fn has_area(laid: &LaidShape) -> bool {
    matches!(laid.shape.content, ShapeContent::Shape | ShapeContent::Picture(_))
        && laid.geometry.paths.iter().any(|path| path.fill != PathFill::None)
}

/// What is cut off of an image when only a part of its shape is left.
fn cropped(crop: RelativeInsets, size: Size, part: Rect) -> RelativeInsets {
    let side = |start: i32, end: i32, from: f64, to: f64, length: f64| {
        let shown = 100_000.0 - f64::from(start) - f64::from(end);
        let share = |distance: f64| (shown * distance / length.max(1.0e-6)).round() as i32;
        (start + share(from), end + share(length - to))
    };
    let (left, right) = side(crop.left, crop.right, part.x, part.right(), size.width);
    let (top, bottom) = side(crop.top, crop.bottom, part.y, part.bottom(), size.height);
    RelativeInsets { left, top, right, bottom }
}

/// Gives a shape another outline, which is in its coordinates in pixels. What is filled stays where
/// it is.
pub(super) fn reshape(shape: &mut Shape, place: &Transform2D, outline: &[ShapePath]) -> bool {
    let bounds = outline.iter().filter_map(ShapePath::bounds).reduce(|one, two| one.union(two));
    let Some(bounds) = bounds else { return false };
    // The shape is turned about its middle, which is another one now.
    let middle = bounds.center() * place.matrix();
    let (width, height) = (pixels_to_emu(bounds.width).max(1), pixels_to_emu(bounds.height).max(1));
    let (x, y) = (pixels_to_emu(middle.x) - width / 2, pixels_to_emu(middle.y) - height / 2);
    let to_emu = Matrix::create_translation(-bounds.x, -bounds.y)
        * Matrix::create_scale(width as f64 / bounds.width.max(1.0e-6), height as f64 / bounds.height.max(1.0e-6));
    let outline: Vec<ShapePath> = outline.iter().map(|path| path.transformed(to_emu)).collect();
    let geometry = GeometryDefinition::of_paths(&outline, width as f64, height as f64);
    let size = place.size();
    if let ShapeContent::Picture(fill) = &mut shape.content {
        let fill = Arc::make_mut(fill);
        fill.crop = cropped(fill.crop, size, bounds);
    }
    let properties = shape.properties_mut();
    if let Some(Fill::Picture(fill)) = &mut properties.fill {
        fill.crop = cropped(fill.crop, size, bounds);
    }
    properties.geometry = Some(Geometry::Custom(Arc::new(geometry)));
    properties.transform = Some(Transform2D { bounds: EmuRect::new(x, y, width, height), ..*place });
    true
}

impl Editor {
    /// Whether the selected shapes can become one.
    pub fn can_merge_shapes(&self) -> bool {
        let (sheet, selected) = (self.sheet(), self.selected());
        let is_free = |laid: &LaidShape| {
            has_area(laid) && sheet.path(laid.shape.id).len() == 1 && !laid.shape.is_locked(ShapeLock::EditPoints)
        };
        selected.len() > 1 && selected.iter().all(|laid| is_free(laid))
    }

    /// Makes one shape of the selected ones, or several with [`Merge::Fragment`]. They look like the
    /// one that was selected first. `false` when nothing would be left.
    pub fn merge_shapes(&mut self, how: Merge) -> bool {
        if !self.can_merge_shapes() {
            return false;
        }
        let selected = self.selected();
        let first = Arc::clone(&selected[0].shape);
        let Some(back) = selected[0].to_sheet().try_invert() else { return false };
        let outlines = selected.iter().map(|laid| {
            let way = laid.to_sheet() * back;
            laid.geometry.paths.iter().map(|path| path.transformed(way)).collect()
        });
        let outlines: Vec<Vec<ShapePath>> = outlines.collect();
        let merged = merge(&outlines.iter().map(Vec::as_slice).collect::<Vec<_>>(), how);
        if merged.is_empty() {
            return false;
        }
        let (place, gone) = (selected[0].transform, self.state.selection.shapes.clone());
        self.run("Merge Shapes", None, |editor| {
            let ids = editor.change_sheet(|sheet| {
                let mut free = sheet.free_id();
                let mut parts: Vec<Arc<Shape>> = Vec::new();
                for outline in &merged {
                    let mut shape = Shape::clone(&first);
                    if !reshape(&mut shape, &place, std::slice::from_ref(outline)) {
                        continue;
                    }
                    // The first one goes on as the shape it was, for its text and its animations.
                    if !parts.is_empty() {
                        shape.id = free;
                        shape.name = format!("Freeform {}", free - 1).as_str().into();
                        shape.text = None;
                        shape.placeholder = None;
                        free += 1;
                    }
                    parts.push(Arc::new(shape));
                }
                let ids: Vec<u32> = parts.iter().map(|shape| shape.id).collect();
                let at = sheet.shapes.iter().position(|shape| shape.id == first.id).unwrap_or(0);
                sheet.shapes.splice(at..=at, parts);
                sheet.shapes.retain(|shape| !gone.contains(&shape.id) || shape.id == first.id);
                clean_up(sheet);
                ids
            });
            editor.state.selection = ids.map(Selection::shapes).unwrap_or_default();
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor, picture};
    use crate::model::SheetRef;
    use ferroui_drawingml::color::DrawingColor;

    fn add(editor: &mut Editor, name: &str, x: i64, y: i64, width: i64, height: i64) -> u32 {
        let bounds = EmuRect::new(x, y, width, height);
        editor.insert_shape("Insert Shape", Shape::drawn(Geometry::of_name(name), bounds), name).unwrap()
    }

    #[test]
    fn merged_shapes_look_like_the_first() {
        let mut editor = editor();
        let one = add(&mut editor, "rect", 1_000_000, 1_000_000, 1_000_000, 1_000_000);
        editor.set_fill(&Fill::Solid(DrawingColor::rgb(0x00AA00)));
        let two = add(&mut editor, "rect", 1_500_000, 1_500_000, 1_000_000, 1_000_000);
        editor.select(Selection::shapes(vec![one, two]));
        assert!(editor.can_merge_shapes() && editor.merge_shapes(Merge::Union));
        assert_eq!(editor.selection().shapes, [one]);
        let sheet = editor.sheet();
        let shape = sheet.shape(one).unwrap();
        assert!(sheet.shape(two).is_none());
        assert_eq!(shape.transform().unwrap().bounds, EmuRect::new(1_000_000, 1_000_000, 1_500_000, 1_500_000));
        assert_eq!(shape.properties.fill, Some(Fill::Solid(DrawingColor::rgb(0x00AA00))));
        assert!(matches!(shape.properties.geometry, Some(Geometry::Custom(_))));
        check(&editor);
        editor.undo();
        assert_eq!(editor.sheet().shapes.len(), sheet.shapes.len() + 1);

        assert!(editor.merge_shapes(Merge::Fragment));
        assert_eq!(editor.selection().shapes.len(), 3);
        check(&editor);
        editor.undo();
        // Nothing would be left of a shape that is taken from itself.
        editor.select(Selection::shape(one));
        assert!(!editor.can_merge_shapes());
    }

    #[test]
    fn a_turned_shape_stays_where_it_is() {
        let mut editor = editor();
        let one = add(&mut editor, "rect", 1_000_000, 1_000_000, 2_000_000, 1_000_000);
        editor.rotate_shapes(30.0);
        let two = add(&mut editor, "ellipse", 4_000_000, 1_000_000, 800_000, 800_000);
        let area = |editor: &Editor, id: u32| {
            let corners = editor.laid().shape(id).unwrap().corners();
            corners.map(|corner| (corner.x.round(), corner.y.round()))
        };
        let before = area(&editor, one);
        editor.select(Selection::shapes(vec![one, two]));
        assert!(editor.merge_shapes(Merge::Subtract));
        assert_eq!(area(&editor, one), before);
    }

    #[test]
    fn a_picture_is_cut_to_a_shape() {
        let mut editor = editor();
        editor.set_view(SheetRef::Slide(0));
        let image = editor.insert_picture(&picture(), "Picture", None).unwrap();
        let bounds = editor.laid().shape(image).unwrap().transform.bounds;
        let half = add(&mut editor, "rect", bounds.x + bounds.width / 2, bounds.y, bounds.width, bounds.height);
        editor.select(Selection::shapes(vec![image, half]));
        assert!(editor.merge_shapes(Merge::Intersect));
        let sheet = editor.sheet();
        let shape = sheet.shape(image).unwrap();
        let crop = shape.picture_fill().unwrap().crop;
        assert!((crop.left - 50_000).abs() < 50 && crop.right.abs() < 50 && crop.top.abs() < 50, "{crop:?}");
        assert!((shape.transform().unwrap().bounds.width - bounds.width / 2).abs() < 2_000);
        check(&editor);
    }
}
