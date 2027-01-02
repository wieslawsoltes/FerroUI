//! What a table has around it under the pointer: its handle, its corner, and the marks that add
//! rows and columns.

use super::{run, stage, Stage};
use ferroui_base::{Point, Rect, Vector};
use ferroui_word_model::{Path, StoryId};

fn with_table() -> Stage {
    let stage = stage();
    stage.session.edit(|editor| editor.insert_table(2, 2));
    stage.show();
    stage
}

impl Stage {
    fn table_place(&self) -> Rect {
        self.session.locate(|_, locator| {
            let tables = locator.tables(0, StoryId::BODY);
            tables[0].1.bounds()
        })
    }

    /// The numbers of the rows and the columns.
    fn table_size(&self) -> (usize, usize) {
        self.session.read(|editor| {
            let table = editor.document().body().table(&Path::top(0)).unwrap();
            (table.rows.len(), table.rows[0].cells.len())
        })
    }

    /// Clicks beside a place of the page, by pixels of the window.
    fn click_beside(&self, at: Point, by: Vector) {
        let at = self.in_window(at);
        let at = Point::new(at.x + by.x, at.y + by.y);
        self.press(at, at);
    }

    fn drag_from(&self, at: Point, offset: Vector, by: Vector) {
        let at = self.in_window(at);
        let from = Point::new(at.x + offset.x, at.y + offset.y);
        // The handles are there when the pointer is.
        self.press(from, Point::new(from.x + by.x, from.y + by.y));
    }
}

#[test]
fn marks_beside_a_table_add_rows_and_columns() {
    run(|| {
        let stage = with_table();
        assert_eq!(stage.table_size(), (2, 2));
        let place = stage.table_place();
        let middle = Point::new(place.x, place.y + place.height / 2.0);
        stage.click_beside(middle, Vector::new(-17.0, 0.0));
        assert_eq!(stage.table_size(), (3, 2));
        let middle = Point::new(place.x + place.width / 2.0, place.y);
        stage.click_beside(middle, Vector::new(0.0, -17.0));
        assert_eq!(stage.table_size(), (3, 3));
        // Between the marks a click selects a row.
        let place = stage.table_place();
        stage.click_beside(place.position(), Vector::new(-8.0, 10.0));
        let cells = stage.session.read(|editor| editor.selected_cells());
        assert_eq!(cells.map(|cells| cells.rows), Some((0, 0)));
        assert_eq!(stage.table_size(), (3, 3));
        for _ in 0..2 {
            stage.keys("Ctrl+Z");
        }
        assert_eq!(stage.table_size(), (2, 2));
    });
}

#[test]
fn a_table_is_sized_at_its_corner_and_moved_at_its_handle() {
    run(|| {
        let stage = with_table();
        let old = stage.table_place();
        let (corner, offset) = (old.bottom_right(), Vector::new(5.0, 5.0));
        stage.drag_from(corner, offset, Vector::new(-60.0, 40.0));
        let new = stage.table_place();
        assert!((new.width - old.width + 60.0).abs() < 2.0, "{old} {new}");
        assert!((new.height - old.height - 40.0).abs() < 2.0, "{old} {new}");

        stage.drag_from(
            new.position(),
            Vector::new(-9.0, -9.0),
            Vector::new(50.0, 70.0),
        );
        let moved = stage.table_place();
        assert!((moved.x - new.x - 50.0).abs() < 1.0, "{new} {moved}");
        assert!((moved.y - new.y - 70.0).abs() < 1.0, "{new} {moved}");
        let is_loose = stage.session.read(|editor| {
            let table = editor.document().body().table(&Path::top(0)).unwrap();
            table.props.position.is_some()
        });
        assert!(is_loose);
        // Each was one step.
        stage.keys("Ctrl+Z");
        assert_eq!(stage.table_place(), new);
        stage.keys("Ctrl+Z");
        assert_eq!(stage.table_place(), old);
    });
}
