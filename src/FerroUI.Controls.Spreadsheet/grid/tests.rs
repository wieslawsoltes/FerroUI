//! Tests of the grid of cells with the pointer and the keys of a window.

use super::{CellEditMode, GridRequest, SpreadsheetGrid};
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, ALT, CONTROL, NONE, SHIFT};
use ferroui_base::input::Key;
use ferroui_base::{Point, Vector};
use ferroui_spreadsheet_core::worksheet::ViewMode;
use ferroui_spreadsheet_core::{CellValue, Workbook, Worksheet};
use std::cell::RefCell;
use std::rc::Rc;

fn stage(cells: &[(&str, &str)]) -> Stage<SpreadsheetGrid> {
    let (session, control) = (session_with(cells), SpreadsheetGrid::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 900.0, 600.0);
    control.focus_cells();
    settle();
    Stage { window, control, session }
}

impl Stage<SpreadsheetGrid> {
    /// The center of a cell in the window.
    pub(super) fn at(&self, text: &str) -> Point {
        self.control.place_of(range(text)).unwrap().center()
    }

    pub(super) fn click(&self, text: &str) {
        self.click_at(self.at(text), NONE);
    }
}

#[test]
fn a_cell_is_typed_into() {
    run(|| {
        let stage = stage(&[]);
        stage.text("12");
        assert_eq!(stage.control.edit_mode(), Some(CellEditMode::Enter));
        assert_eq!(stage.control.edit_text().as_deref(), Some("12"));
        stage.key(Key::Enter, NONE);
        assert_eq!((stage.shown("A1"), stage.selection()), ("12".into(), "A2 in A2".into()));
        stage.text("=A1*2");
        stage.key(Key::Tab, NONE);
        assert_eq!((stage.shown("A2"), stage.input("A2"), stage.selection()), ("24".into(), "=A1*2".into(), "B2 in B2".into()));
        // Enter goes back to the column where Tab began.
        stage.text("x");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.selection(), "A3 in A3");
        stage.key(Key::Z, CONTROL);
        assert_eq!(stage.shown("B2"), "");
        stage.key(Key::Y, CONTROL);
        assert_eq!(stage.shown("B2"), "x");
        // Escape takes the typed text back.
        stage.click("A1");
        stage.text("7");
        stage.key(Key::Escape, NONE);
        assert_eq!((stage.shown("A1"), stage.control.edit_mode()), ("12".into(), None));
        // An arrow ends what was typed, but moves the caret after F2.
        stage.text("8");
        stage.key(Key::Right, NONE);
        assert_eq!((stage.shown("A1"), stage.selection()), ("8".into(), "B1 in B1".into()));
        stage.key(Key::Left, NONE);
        stage.key(Key::F2, NONE);
        stage.key(Key::Left, NONE);
        stage.text("1");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.shown("A1"), "18");
        stage.key(Key::Up, NONE);
        stage.key(Key::Delete, NONE);
        assert_eq!(stage.shown("A1"), "");
        stage.close();
    });
}

#[test]
fn a_double_click_edits_the_cell() {
    run(|| {
        let stage = stage(&[("B2", "abc")]);
        let at = stage.at("B2");
        stage.click_at(at, NONE);
        stage.click_at(at, NONE);
        assert_eq!(stage.control.edit_mode(), Some(CellEditMode::Edit));
        stage.key(Key::End, NONE);
        stage.text("d");
        // A press on another cell ends it.
        stage.click("D5");
        assert_eq!((stage.shown("B2"), stage.selection()), ("abcd".into(), "D5 in D5".into()));
        stage.close();
    });
}

#[test]
fn references_are_pointed_at() {
    run(|| {
        let stage = stage(&[("A1", "1"), ("A2", "2"), ("A3", "3"), ("B1", "10")]);
        stage.click("C1");
        stage.text("=SUM(");
        stage.drag(stage.at("A1"), stage.at("A3"), NONE);
        assert_eq!(stage.control.edit_text().as_deref(), Some("=SUM(A1:A3"));
        stage.text(")+");
        stage.click("B1");
        assert_eq!(stage.control.edit_text().as_deref(), Some("=SUM(A1:A3)+B1"));
        stage.key(Key::F4, NONE);
        assert_eq!(stage.control.edit_text().as_deref(), Some("=SUM(A1:A3)+$B$1"));
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.shown("C1"), "16");
        // The arrows point as well, from the cell of the formula.
        stage.click("C2");
        stage.text("=");
        stage.key(Key::Left, NONE);
        stage.key(Key::Left, SHIFT);
        assert_eq!(stage.control.edit_text().as_deref(), Some("=A2:B2"));
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.shown("C2"), "");
        stage.close();
    });
}

#[test]
fn functions_are_completed() {
    run(|| {
        let stage = stage(&[("A1", "4")]);
        stage.click("B1");
        stage.text("=SUMI");
        let (items, chosen) = stage.control.list_items();
        assert!(stage.control.is_list_open());
        assert_eq!((items, chosen), (vec!["SUMIF".to_owned(), "SUMIFS".to_owned()], Some(0)));
        stage.key(Key::Down, NONE);
        stage.key(Key::Tab, NONE);
        assert_eq!(stage.control.edit_text().as_deref(), Some("=SUMIFS("));
        assert!(!stage.control.is_list_open());
        stage.key(Key::Escape, NONE);
        stage.close();
    });
}

#[test]
fn the_keys_move_and_extend_the_selection() {
    run(|| {
        let stage = stage(&[("A1", "1"), ("A2", "2"), ("A3", "3"), ("C3", "4")]);
        stage.key(Key::Down, CONTROL);
        assert_eq!(stage.selection(), "A3 in A3");
        stage.key(Key::Right, CONTROL | SHIFT);
        assert_eq!(stage.selection(), "A3 in A3:C3");
        stage.key(Key::Home, CONTROL);
        stage.key(Key::End, CONTROL);
        assert_eq!(stage.selection(), "C3 in C3");
        stage.key(Key::Space, SHIFT);
        assert_eq!(stage.selection(), "C3 in 3:3");
        stage.key(Key::Space, CONTROL);
        stage.click("A1");
        stage.key(Key::A, CONTROL);
        assert_eq!(stage.selection(), "A1 in A1:A3");
        // Enter walks within the selection.
        stage.keys(&[Key::Enter, Key::Enter, Key::Enter]);
        assert_eq!(stage.selection(), "A1 in A1:A3");
        stage.key(Key::PageDown, NONE);
        let row = stage.session.active_cell().row;
        assert!(row > 15, "{row}");
        assert!(stage.control.layout().unwrap().visible(0, 0).contains(stage.session.active_cell()));
        stage.close();
    });
}

#[test]
fn the_pointer_selects_cells_and_lines() {
    run(|| {
        let stage = stage(&[]);
        stage.drag(stage.at("B2"), stage.at("C4"), NONE);
        assert_eq!(stage.selection(), "B2 in B2:C4");
        stage.click_at(stage.at("E6"), CONTROL);
        assert_eq!(stage.selection(), "E6 in B2:C4,E6");
        stage.click_at(stage.at("F8"), SHIFT);
        assert_eq!(stage.selection(), "E6 in B2:C4,E6:F8");
        let heading = |text: &str| Point::new(stage.at(text).x, 6.0);
        stage.drag(heading("B1"), heading("D1"), NONE);
        assert_eq!(stage.selection(), "B1 in B:D");
        stage.click_at(Point::new(6.0, stage.at("A3").y), NONE);
        assert_eq!(stage.selection(), "A3 in 3:3");
        stage.close();
    });
}

#[test]
fn lines_get_another_size() {
    run(|| {
        let stage = stage(&[("B3", "A rather long text for one cell")]);
        let place = stage.control.place_of(range("B2")).unwrap();
        let edge = Point::new(place.right(), 6.0);
        stage.drag(edge, Point::new(edge.x + 40.0, edge.y), NONE);
        let wider = stage.control.place_of(range("B2")).unwrap();
        assert_eq!(wider.width, place.width + 40.0);
        let edge = Point::new(6.0, wider.bottom());
        stage.drag(edge, Point::new(edge.x, edge.y + 20.0), NONE);
        assert_eq!(stage.control.place_of(range("B2")).unwrap().height, wider.height + 20.0);
        // A double click fits the column to its texts.
        let edge = Point::new(wider.right(), 6.0);
        stage.click_at(edge, NONE);
        stage.click_at(edge, NONE);
        let fitted = stage.control.place_of(range("B2")).unwrap().width;
        assert!(fitted > 150.0 && fitted < 260.0, "{fitted}");
        stage.key(Key::Z, CONTROL);
        assert_eq!(stage.control.place_of(range("B2")).unwrap().width, wider.width);
        stage.close();
    });
}

#[test]
fn cells_are_filled_and_moved() {
    run(|| {
        let stage = stage(&[("A1", "1"), ("A2", "3"), ("C1", "x")]);
        stage.drag(stage.at("A1"), stage.at("A2"), NONE);
        let corner = stage.control.place_of(range("A1:A2")).unwrap().bottom_right();
        stage.drag(corner, stage.at("A5"), NONE);
        assert_eq!((stage.shown("A5"), stage.selection()), ("9".into(), "A1 in A1:A5".into()));
        // The border moves the cells.
        stage.click("C1");
        let place = stage.control.place_of(range("C1")).unwrap();
        stage.drag(Point::new(place.center().x, place.bottom()), stage.at("D4"), NONE);
        assert_eq!((stage.shown("C1"), stage.shown("D4"), stage.selection()), ("".into(), "x".into(), "D4 in D4".into()));
        // With Control it copies them.
        let place = stage.control.place_of(range("D4")).unwrap();
        stage.drag(Point::new(place.center().x, place.bottom()), stage.at("E8"), CONTROL);
        assert_eq!((stage.shown("D4"), stage.shown("E8")), ("x".into(), "x".into()));
        stage.close();
    });
}

#[test]
fn cells_are_copied_and_pasted() {
    run(|| {
        let stage = stage(&[("A1", "2"), ("B1", "=A1*2"), ("A3", "5")]);
        stage.click("B1");
        stage.key(Key::C, CONTROL);
        assert!(stage.session.copied_cells().is_some());
        stage.click("B3");
        stage.key(Key::V, CONTROL);
        assert_eq!((stage.input("B3"), stage.shown("B3")), ("=A3*2".into(), "10".into()));
        // Escape takes the frame away.
        stage.key(Key::Escape, NONE);
        assert!(stage.session.copied_cells().is_none());
        stage.click("A3");
        stage.key(Key::X, CONTROL);
        stage.click("D1");
        stage.key(Key::Enter, NONE);
        assert_eq!((stage.shown("A3"), stage.shown("D1"), stage.input("B3")), ("".into(), "5".into(), "=D1*2".into()));
        stage.control.paste_text("1\t2\n3\t4");
        assert_eq!((stage.shown("E2"), stage.selection()), ("4".into(), "D1 in D1:E2".into()));
        stage.close();
    });
}

#[test]
fn the_wheel_scrolls_and_zooms() {
    run(|| {
        let stage = stage(&[]);
        let at = stage.at("C10");
        use ferroui_platform_integration::headless::HeadlessWindowExtensions;
        stage.window.mouse_wheel(at, Vector::new(0.0, -2.0), NONE);
        settle();
        assert!(stage.control.place_of(range("A1")).is_none_or(|place| place.y < 0.0));
        stage.window.mouse_wheel(at, Vector::new(0.0, 2.0), NONE);
        settle();
        let before = stage.control.place_of(range("C10")).unwrap();
        stage.window.mouse_wheel(at, Vector::new(0.0, 1.0), CONTROL);
        settle();
        assert_eq!(stage.control.zoom_percent(), 110);
        let after = stage.control.place_of(range("C10")).unwrap();
        assert!(after.height > before.height && after.contains(at), "{after:?}");
        stage.close();
    });
}

#[test]
fn a_list_gives_the_values_of_a_cell() {
    run(|| {
        let stage = stage(&[("A1", "North"), ("A2", "South")]);
        stage.click("A3");
        stage.key(Key::Down, ALT);
        assert_eq!(stage.control.list_items().0, ["North", "South"]);
        stage.keys(&[Key::Down, Key::Enter]);
        assert_eq!((stage.shown("A3"), stage.control.is_list_open()), ("South".into(), false));
        stage.close();
    });
}

#[test]
fn a_filter_asks_for_its_list() {
    run(|| {
        let stage = stage(&[("A1", "Name"), ("A2", "b"), ("A3", "a")]);
        let sheet = stage.session.active_sheet();
        stage.session.edit("Filter", None, |workbook| workbook.toggle_filter(sheet, range("A1:A3")));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&asked);
        let _handler = stage.control.requested(move |request| {
            if let GridRequest::Filter(at, _) = request {
                seen.borrow_mut().push(*at);
            }
        });
        let place = stage.control.place_of(range("A1")).unwrap();
        stage.click_at(Point::new(place.right() - 8.0, place.bottom() - 8.0), NONE);
        assert_eq!(*asked.borrow(), [cell("A1")]);
        assert_eq!(
            stage.session.read_workbook(|workbook| workbook.sheet(sheet).unwrap().cells.value(cell("A2"))),
            CellValue::from("b")
        );
        stage.close();
    });
}

#[test]
fn breaks_between_pages_are_dragged() {
    run(|| {
        let stage = stage(&[("A1", "1"), ("J60", "2")]);
        let breaks = |stage: &Stage<SpreadsheetGrid>| {
            let breaks = |_: &Workbook, sheet: &Worksheet| (sheet.page.row_breaks.clone(), sheet.page.column_breaks.clone());
            stage.session.read_sheet(breaks).unwrap()
        };
        stage.session.change_view(|view| view.set_mode(ViewMode::PageBreakPreview));
        settle();
        assert_eq!(stage.control.zoom_percent(), 60);
        // The line behind row 45, in the middle of a column.
        let above = |cell: &str| {
            let place = stage.control.place_of(range(cell)).unwrap();
            Point::new(place.center().x, place.y)
        };
        stage.drag(above("C46"), above("C31"), NONE);
        assert_eq!(breaks(&stage), (vec![30], vec![]));
        stage.drag(above("C31"), above("C21"), NONE);
        assert_eq!(breaks(&stage), (vec![20], vec![]));
        stage.key(Key::Z, CONTROL);
        assert_eq!(breaks(&stage), (vec![30], vec![]));
        stage.close();
    });
}

#[test]
fn page_layout_has_margins_around_the_cells() {
    run(|| {
        let stage = stage(&[("A1", "1"), ("J60", "2")]);
        let before = stage.control.place_of(range("A1")).unwrap();
        stage.session.change_view(|view| view.set_mode(ViewMode::PageLayout));
        settle();
        let place = stage.control.place_of(range("A1")).unwrap();
        // The margins of 0.7 and 0.75 inches, and some room around the paper.
        assert_eq!((place.x - before.x, place.y - before.y), (24.0 + 67.0, 24.0 + 72.0));
        stage.click("B3");
        assert_eq!(stage.selection(), "B3 in B3");
        // A click into the margin selects nothing, but asks for the headers.
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&asked);
        let _watch = stage.control.requested(move |request| seen.borrow_mut().push(request.clone()));
        stage.click_at(Point::new(place.x + 30.0, place.y - 30.0), NONE);
        assert_eq!(stage.selection(), "B3 in B3");
        assert_eq!(*asked.borrow(), [GridRequest::Headers { is_footer: false }]);
        // The first row of the next page is behind the margins of both.
        let rows = |cell: &str| stage.control.place_of(range(cell)).unwrap().y;
        assert_eq!(rows("A46") - rows("A1"), 1056.0 + 24.0);
        stage.close();
    });
}

#[test]
fn a_window_is_split_in_parts() {
    run(|| {
        use ferroui_platform_integration::headless::HeadlessWindowExtensions;
        let stage = stage(&[]);
        let grid = &stage.control;
        let wheel = |at: Point, lines: f64| {
            stage.window.mouse_wheel(at, Vector::new(0.0, lines), NONE);
            settle();
        };
        let cell_at = |at: Point| match grid.hit(at) {
            Some(ferroui_spreadsheet_rendering::Hit::Cell { cell, .. }) => cell.to_string(),
            other => panic!("{other:?}"),
        };
        stage.click("C5");
        let corner = grid.place_of(range("C5")).unwrap().top_left();
        grid.toggle_split();
        settle();
        // Nothing moves when the lines appear.
        assert_eq!(grid.place_of(range("C5")).unwrap().top_left(), corner);
        let (above, below) = (Point::new(corner.x - 20.0, corner.y - 30.0), Point::new(corner.x + 200.0, corner.y + 100.0));
        let (first, second) = (cell_at(above), cell_at(below));
        wheel(below, -4.0);
        assert_eq!(cell_at(above), first);
        let moved: ferroui_spreadsheet_core::CellRef = cell_at(below).parse().unwrap();
        assert_eq!(moved.row, second.parse::<ferroui_spreadsheet_core::CellRef>().unwrap().row + 12);
        wheel(above, -2.0);
        assert_eq!(cell_at(below), moved.to_string());
        assert_ne!(cell_at(above), first);
        wheel(above, 2.0);
        // Keys scroll the part with the cell that was clicked.
        stage.click_at(above, NONE);
        assert_eq!(stage.selection(), format!("{first} in {first}"));
        for _ in 0..4 {
            stage.key(Key::Down, NONE);
        }
        assert_eq!(cell_at(below), moved.to_string());
        let active = stage.session.active_cell();
        assert!(grid.place_of(ferroui_spreadsheet_core::RangeRef::cell(active)).unwrap().bottom() <= corner.y + 1.0);
        // The next part shows the same cell where it is there.
        stage.key(Key::F6, NONE);
        stage.key(Key::F6, NONE);
        stage.key(Key::Down, NONE);
        assert!(grid.place_of(ferroui_spreadsheet_core::RangeRef::cell(stage.session.active_cell())).unwrap().y >= corner.y);
        // The lines can be dragged, and away.
        let line = Point::new(corner.x - 2.0, corner.y + 200.0);
        stage.drag(line, Point::new(line.x + 100.0, line.y), NONE);
        let at =
            |stage: &Stage<SpreadsheetGrid>| stage.session.read_sheet(|_, sheet| sheet.view.split.map(|split| split.at)).unwrap();
        assert_eq!(at(&stage).unwrap().0, (line.x + 100.0) * 0.75);
        stage.drag(Point::new(line.x + 99.0, line.y), Point::new(2.0, line.y), NONE);
        assert_eq!(at(&stage).unwrap().0, 0.0);
        stage.drag(Point::new(300.0, corner.y - 2.0), Point::new(300.0, 2.0), NONE);
        assert_eq!(at(&stage), None);
        assert_eq!(grid.layout().unwrap().panes().count(), 1);
        // At the first cell the lines are in the middle, and they go away together.
        stage.key(Key::Home, CONTROL);
        grid.toggle_split();
        settle();
        assert_eq!(grid.layout().unwrap().panes().count(), 4);
        grid.toggle_split();
        settle();
        assert_eq!((at(&stage), grid.layout().unwrap().panes().count()), (None, 1));
        stage.close();
    });
}
