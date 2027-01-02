//! The points of the outline of a shape.

use super::merge::reshape;
use super::Editor;
use crate::model::{ShapeContent, ShapeLock};
use ferroui_drawingml::geometry::{Outline, ShapePath};

impl Editor {
    /// The selected shape, when its points can be moved.
    pub fn shape_for_points(&self) -> Option<u32> {
        let id = self.selection().single()?;
        let sheet = self.sheet();
        let shape = sheet.shape(id)?;
        let has_outline = matches!(shape.content, ShapeContent::Shape | ShapeContent::Picture(_));
        (has_outline && !shape.is_locked(ShapeLock::EditPoints)).then_some(id)
    }

    /// The outline of a shape, in the coordinates of the sheet in pixels.
    pub fn shape_outline(&self, id: u32) -> Option<Outline> {
        let laid = self.laid();
        let shape = laid.shape(id)?;
        let to_sheet = shape.to_sheet();
        let paths: Vec<ShapePath> = shape.geometry.paths.iter().map(|path| path.transformed(to_sheet)).collect();
        Some(Outline::new(&paths)).filter(|outline| outline.nodes().next().is_some())
    }

    /// Gives a shape another outline, in the coordinates of the sheet. It is a freeform then.
    pub fn set_shape_outline(&mut self, name: &'static str, id: u32, outline: &Outline) -> bool {
        let laid = self.laid();
        let Some(shape) = laid.shape(id) else { return false };
        let Some(back) = shape.to_sheet().try_invert() else { return false };
        let paths: Vec<ShapePath> = outline.to_paths().iter().map(|path| path.transformed(back)).collect();
        let place = shape.transform;
        self.run(name, None, |editor| {
            let changed = editor.change_sheet(|sheet| {
                let change = |shape: &mut crate::model::Shape| {
                    reshape(shape, &place, &paths).then(|| shape.transform()).flatten()
                };
                sheet.change_shape(id, change).flatten()
            });
            let Some(place) = changed.flatten() else { return false };
            editor.set_transforms(&[(id, place)]);
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::tests::{check, editor};
    use crate::edit::Selection;
    use crate::model::Shape;
    use ferroui_drawingml::geometry::{NodeIndex, NodeKind};
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;
    use ferroui_geometry::Point;

    #[test]
    fn a_point_is_moved_and_the_others_stay() {
        let mut editor = editor();
        let place = EmuRect::new(952_500, 952_500, 952_500, 952_500);
        let shape = Shape::drawn(Geometry::of_name("rect"), place);
        let id = editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap();
        assert_eq!(editor.shape_for_points(), Some(id));
        let mut outline = editor.shape_outline(id).unwrap();
        let corner = NodeIndex { node: 2, ..NodeIndex::default() };
        assert_eq!(outline.node(corner).unwrap().at, Point::new(200.0, 200.0));
        outline.move_node(corner, Point::new(250.0, 220.0));
        assert!(editor.set_shape_outline("Edit Points", id, &outline));
        let sheet = editor.sheet();
        let bounds = sheet.shape(id).unwrap().transform().unwrap().bounds;
        assert_eq!(bounds, EmuRect::new(952_500, 952_500, 1_428_750, 1_143_000));
        let now = editor.shape_outline(id).unwrap();
        for ((_, one), (_, two)) in now.nodes().zip(outline.nodes()) {
            assert!((one.at.x - two.at.x).abs() < 0.01 && (one.at.y - two.at.y).abs() < 0.01);
        }
        check(&editor);
        editor.undo();
        assert_eq!(editor.sheet().shape(id).unwrap().transform().unwrap().bounds, place);
    }

    #[test]
    fn points_of_a_turned_shape_in_a_group_stay_in_place() {
        let mut editor = editor();
        let mut add = |name: &str, x: i64| {
            let bounds = EmuRect::new(x, 1_000_000, 1_500_000, 800_000);
            editor.insert_shape("Insert Shape", Shape::drawn(Geometry::of_name(name), bounds), name).unwrap()
        };
        let (one, two) = (add("ellipse", 1_000_000), add("rect", 4_000_000));
        editor.select(Selection::shape(one));
        editor.rotate_shapes(40.0);
        editor.select(Selection::shapes(vec![one, two]));
        assert!(editor.group());
        let mut outline = editor.shape_outline(one).unwrap();
        let side = NodeIndex { node: 1, ..NodeIndex::default() };
        let at = outline.node(side).unwrap().at;
        outline.move_node(side, Point::new(at.x - 60.0, at.y - 90.0));
        outline.set_kind(side, NodeKind::Corner);
        assert!(editor.set_shape_outline("Edit Points", one, &outline));
        let now = editor.shape_outline(one).unwrap();
        for ((_, one), (_, two)) in now.nodes().zip(outline.nodes()) {
            assert!((one.at.x - two.at.x).abs() < 0.05 && (one.at.y - two.at.y).abs() < 0.05, "{one:?} {two:?}");
        }
        check(&editor);
    }
}
