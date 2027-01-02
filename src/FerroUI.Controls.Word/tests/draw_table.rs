//! Tables that are drawn with the pencil, and the eraser for their lines.

use super::{run, stage, Stage};
use crate::{WordCommand as C, WordTool};
use ferroui_base::{Point, Rect};
use ferroui_word_model::{Path, StoryId};

impl Stage {
    /// A point of the first page in the window.
    pub(super) fn on_page(&self, at: Point) -> Point {
        let canvas = self.editor.canvas();
        canvas
            .translate_point(canvas.to_canvas(0, at), &self.window)
            .expect("the canvas is in the window")
    }

    fn stroke(&self, from: Point, to: Point) {
        self.press(self.on_page(from), self.on_page(to));
        self.show();
    }

    fn cell_places(&self) -> Vec<(usize, usize, Rect)> {
        let cells = self
            .session
            .locate(|_, locator| locator.cells(0, StoryId::BODY, &Path::top(0)));
        let mut cells: Vec<_> = cells
            .iter()
            .map(|cell| (cell.row, cell.cell, cell.place.bounds()))
            .collect();
        cells.sort_by_key(|(row, cell, _)| (*row, *cell));
        cells
    }

    fn cell_indices(&self) -> Vec<(usize, usize)> {
        let places = self.cell_places();
        places.iter().map(|(row, cell, _)| (*row, *cell)).collect()
    }
}

fn near(one: f64, other: f64) -> bool {
    (one - other).abs() < 2.0
}

#[test]
fn a_table_is_drawn_and_its_lines_are_wiped_away() {
    run(|| {
        let stage = stage();
        stage.show();
        assert!(stage.run(C::DrawTable));
        let (left, top) = stage.session.locate(|editor, locator| {
            let caret = locator.caret(&editor.selection().focus, false, 0);
            let place = caret.expect("a caret").place.bounds();
            (place.x, place.y)
        });
        stage.stroke(
            Point::new(left + 30.0, top + 2.0),
            Point::new(left + 330.0, top + 122.0),
        );
        let frame = stage.cell_places()[0].2;
        assert_eq!(stage.cell_indices(), [(0, 0)]);
        assert!(
            near(frame.width, 300.0) && near(frame.height, 120.0),
            "{frame:?}"
        );
        assert!(near(frame.x, left + 30.0), "{frame:?}");

        // A line from top to bottom, and one through the second cell.
        let x = frame.x + 100.0;
        stage.stroke(
            Point::new(x, frame.y + 4.0),
            Point::new(x + 2.0, frame.bottom() - 4.0),
        );
        assert_eq!(stage.cell_indices(), [(0, 0), (0, 1)]);
        assert!(near(stage.cell_places()[1].2.x, x));
        let y = frame.y + 50.0;
        stage.stroke(Point::new(x + 10.0, y), Point::new(frame.right() - 10.0, y));
        let places = stage.cell_places();
        assert_eq!(stage.cell_indices(), [(0, 0), (0, 1), (1, 1)]);
        assert!(near(places[0].2.height, 120.0), "{places:?}");
        assert!(near(places[2].2.y, y), "{places:?}");

        // From corner to corner of a cell.
        let cell = places[1].2;
        stage.stroke(
            Point::new(cell.x + 4.0, cell.y + 4.0),
            Point::new(cell.right() - 4.0, cell.bottom() - 4.0),
        );
        let has_diagonal = stage.session.read(|editor| {
            let table = editor.document().body().table(&Path::top(0)).unwrap();
            let borders = table.rows[0].cells[1].props.borders.clone();
            borders.is_some_and(|borders| borders.down.is_some())
        });
        assert!(has_diagonal);

        // The pencil stays until Escape, and so does the eraser.
        assert_eq!(stage.editor.canvas().tool(), WordTool::Table);
        assert!(stage.run(C::EraseTable));
        let middle = Point::new(frame.right() - 60.0, y);
        stage.stroke(
            Point::new(middle.x, middle.y - 10.0),
            Point::new(middle.x + 1.0, middle.y + 10.0),
        );
        assert_eq!(stage.cell_indices(), [(0, 0), (0, 1)]);
        stage.click(stage.on_page(Point::new(x, frame.y + 30.0)));
        stage.show();
        assert_eq!(stage.cell_indices(), [(0, 0)]);
        // The frame is only not drawn any more.
        stage.click(stage.on_page(Point::new(frame.x, frame.y + 30.0)));
        stage.show();
        assert_eq!(stage.cell_indices(), [(0, 0)]);
        let left_line = stage.session.read(|editor| {
            let table = editor.document().body().table(&Path::top(0)).unwrap();
            table
                .props
                .borders
                .as_ref()
                .and_then(|borders| borders.left.clone())
        });
        assert!(left_line.is_some_and(|line| !line.is_visible()));
        stage.keys("Escape");
        assert_eq!(stage.editor.canvas().tool(), WordTool::Select);
        for _ in 0..8 {
            stage.keys("Ctrl+Z");
        }
        let tables = stage.session.read(|editor| {
            let blocks = &editor.document().body().blocks;
            blocks
                .iter()
                .filter(|block| block.table().is_some())
                .count()
        });
        assert_eq!(tables, 0);
    });
}
