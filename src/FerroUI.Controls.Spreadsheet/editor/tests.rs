//! Tests of the whole editor with the pointer and the keys of a window.

use super::SpreadsheetEditor;
use crate::charts::object_of;
use crate::commands::EditorCommand as C;
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, CONTROL, NONE, SHIFT};
use crate::EditorContext;
use ferroui_base::input::Key;
use ferroui_base::{ObjectType, Point, Ref, Upcast, Visual};
use ferroui_controls::documents::Run;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Button, ComboBox, Control, DockPanel, TextBlock, TextBox};
use ferroui_openxml_charts::ChartKind;
use ferroui_spreadsheet_core::conditional::ConditionKind;
use ferroui_spreadsheet_core::control::ControlKind;
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::formula::Expression;
use ferroui_spreadsheet_core::problems::{Problem, ProblemSet};
use ferroui_spreadsheet_core::{CellRef, CellValue, ErrorKind, SheetKind, Workbook};
use ferroui_spreadsheet_xlsx::{FileFormat, Source};
use std::rc::Rc;

const LIST: [(&str, &str); 12] = [
    ("A1", "Fruit"),
    ("B1", "Count"),
    ("C1", "Price"),
    ("A2", "Plums"),
    ("B2", "8"),
    ("C2", "1.5"),
    ("A3", "Apples"),
    ("B3", "3"),
    ("C3", "2"),
    ("A4", "Pears"),
    ("B4", "5"),
    ("C4", "=B4/2"),
];

const SALES: [(&str, &str); 24] = [
    ("A1", "Region"),
    ("B1", "Product"),
    ("C1", "Units"),
    ("D1", "Price"),
    ("A2", "North"),
    ("B2", "Tea"),
    ("C2", "4"),
    ("D2", "10"),
    ("A3", "North"),
    ("B3", "Coffee"),
    ("C3", "3"),
    ("D3", "20"),
    ("A4", "South"),
    ("B4", "Tea"),
    ("C4", "5"),
    ("D4", "10"),
    ("A5", "South"),
    ("B5", "Juice"),
    ("C5", "1"),
    ("D5", "7"),
    ("A6", "East"),
    ("B6", "Tea"),
    ("C6", "2"),
    ("D6", "11"),
];

fn stage(cells: &[(&str, &str)]) -> Stage<SpreadsheetEditor> {
    let (session, control) = (session_with(cells), SpreadsheetEditor::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1100.0, 800.0);
    control.focus_cells();
    settle();
    Stage { window, control, session }
}

/// The controls of a kind below another one, in the order of the tree.
fn all_of<T: ObjectType>(root: &Visual) -> Vec<Ref<T>> {
    root.get_visual_descendants().filter_map(|visual| visual.cast::<T>()).collect()
}

impl Stage<SpreadsheetEditor> {
    fn select(&self, text: &str) {
        let ranges: Vec<_> = text.split(',').map(range).collect();
        self.session.select(&ranges, ranges.last().unwrap().start);
        settle();
    }

    fn execute(&self, command: C) -> bool {
        let done = self.control.execute(command);
        settle();
        done
    }

    fn card(&self) -> Ref<Visual> {
        self.control.dialogs.borrow().last().expect("a dialog").card.clone().upcast()
    }

    /// The control of a dialog beside a label.
    fn field<T: ObjectType + Upcast<Visual>>(&self, name: &str) -> Ref<T> {
        let rows = all_of::<DockPanel>(&self.card()).into_iter().filter(|row| row.is_effectively_visible());
        let named = |row: &Ref<DockPanel>| {
            let label = row.children().to_vec().into_iter().find_map(|child| child.cast::<TextBlock>());
            label.and_then(|label| label.text()).as_deref() == Some(name)
        };
        let row = rows.into_iter().find(named).unwrap_or_else(|| panic!("no row {name}"));
        row.children().to_vec().into_iter().find_map(|child| child.cast::<T>()).expect("a control of the kind")
    }

    fn type_in(&self, name: &str, text: &str) {
        self.field::<TextBox>(name).set_text(Some(text));
    }

    fn choose(&self, name: &str, index: i32) {
        self.field::<ComboBox>(name).set_selected_index(index);
        settle();
    }

    /// Presses a button or a check of the open dialog.
    fn press_named(&self, name: &str) {
        let shown = |content: Option<std::rc::Rc<dyn ferroui_base::AnyValue>>| {
            content.and_then(|content| content.downcast_ref::<String>().cloned()).unwrap_or_default()
        };
        let card = self.card();
        let buttons = all_of::<Button>(&card);
        let button = buttons.into_iter().find(|button| shown(button.content()) == name && button.is_effectively_visible());
        let button = button.unwrap_or_else(|| panic!("no button {name}"));
        let center = button.bounds().size();
        let at = button.translate_point(ferroui_base::Point::new(center.width / 2.0, center.height / 2.0), &self.window);
        self.click_at(at.unwrap(), NONE);
    }

    /// Runs an entry of the menu of a cell with a mistake.
    fn press_entry(&self, problem: Problem, name: &str) {
        let entries = self.control.problem_entries(problem);
        let run = entries.into_iter().find_map(|entry| match entry {
            super::menus::Entry::Other(known, _, run) if known == name => Some(run),
            _ => None,
        });
        run.unwrap_or_else(|| panic!("no entry {name}"))(&self.control);
        settle();
    }

    fn accept(&self) {
        self.control.accept_dialog();
        settle();
    }

    fn title(&self) -> String {
        self.control.dialog_title().unwrap_or_default()
    }

    /// Makes a pivot table of the cells on a new worksheet, and checks fields of its list.
    fn make_pivot(&self, fields: &[&str]) {
        self.select("B2");
        self.execute(C::InsertPivotTable);
        self.accept();
        assert!(
            !self.control.has_dialog(),
            "{}: {:?}",
            self.title(),
            all_of::<TextBlock>(&self.card()).iter().filter_map(|text| text.text()).collect::<Vec<_>>()
        );
        for name in fields {
            self.check_field(name);
        }
    }

    fn drag_plain(&self, from: ferroui_base::Point, to: ferroui_base::Point) {
        self.drag(from, to, NONE);
    }

    /// A point of the grid in the window.
    fn at_grid(&self, at: ferroui_base::Point) -> ferroui_base::Point {
        self.control.grid().translate_point(at, &self.window).unwrap()
    }

    fn check_field(&self, name: &str) {
        let pivot = self.control.active_pivot().expect("a pivot table");
        self.control.pivot_field_list().check(pivot.cache.field_named(name).expect("a field"));
        settle();
    }

    /// The shown texts of cells, row by row.
    fn grid_of(&self, text: &str) -> Vec<String> {
        let range = range(text);
        let row = |row: u32| {
            let cells = (range.start.column..=range.end.column).map(|column| CellRef::new(row, column).to_string());
            cells.map(|at| self.shown(&at)).collect::<Vec<_>>().join("|")
        };
        (range.start.row..=range.end.row).map(row).collect()
    }

    fn drawings(&self) -> usize {
        self.session.read_sheet(|_, sheet| sheet.drawings.len()).unwrap()
    }
}

#[test]
fn the_bar_shows_and_changes_the_cell() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("C4");
        assert_eq!(crate::grid::text_of(stage.control.formula_box()), "=B4/2");
        assert_eq!(stage.control.selection_name(), "C4");
        assert_eq!(stage.control.summary_text(), "");
        stage.select("B2:B4");
        assert_eq!(stage.control.summary_text(), "Average: 5.333333333     Count: 3     Sum: 16");

        stage.select("C4");
        stage.control.formula_box().focus();
        settle();
        stage.key(Key::End, NONE);
        stage.text("+1");
        stage.key(Key::Enter, NONE);
        assert_eq!((stage.input("C4").as_str(), stage.shown("C4").as_str()), ("=B4/2+1", "3.5"));
        // The name box goes to a cell, and gives the selected cells a name.
        assert!(stage.control.grid().go_to("B7"));
        assert_eq!(stage.selection(), "B7 in B7");
        stage.close();
    });
}

#[test]
fn commands_follow_the_state() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("A1:C1");
        let status = stage.control.status().unwrap();
        assert!(!status.is_checked(C::Bold) && status.is_enabled(C::Bold) && !status.is_enabled(C::ChartTitle));
        stage.key(Key::B, CONTROL);
        assert!(stage.control.status().unwrap().is_checked(C::Bold));
        stage.key(Key::Z, CONTROL);
        assert!(!stage.control.status().unwrap().is_checked(C::Bold));
        stage.select("B5");
        assert!(stage.execute(C::AutoSum));
        stage.key(Key::Enter, NONE);
        assert_eq!((stage.input("B5").as_str(), stage.shown("B5").as_str()), ("=SUM(B2:B4)", "16"));
        stage.control.set_is_read_only(true);
        assert!(!stage.execute(C::Bold) && !stage.execute(C::DeleteRows));
        assert!(stage.execute(C::SelectAll));
        stage.close();
    });
}

#[test]
fn a_question_waits_below_a_message() {
    run(|| {
        let stage = stage(&LIST);
        stage.key(Key::G, CONTROL);
        assert_eq!(stage.title(), "Go To");
        stage.type_in("Reference", "nowhere at all");
        stage.key(Key::Enter, NONE);
        assert_eq!((stage.title().as_str(), stage.control.dialogs.borrow().len()), ("Go To", 2));
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.field::<TextBox>("Reference").text().as_deref(), Some("nowhere at all"));
        stage.type_in("Reference", "C3:C4");
        stage.accept();
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.selection(), "C3 in C3:C4");
        // The cells have the keys again.
        stage.key(Key::Down, NONE);
        assert_eq!(stage.selection(), "C4 in C4");
        stage.close();
    });
}

#[test]
fn a_range_is_chosen_while_a_dialog_is_open() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("E1");
        stage.execute(C::DefineName);
        let refers = stage.field::<TextBox>("Refers to");
        refers.focus();
        settle();
        let grid = stage.control.grid().clone();
        let corner = grid.translate_point(ferroui_base::Point::default(), &stage.window).unwrap();
        let at = |text: &str| {
            let center = grid.place_of(range(text)).unwrap().center();
            ferroui_base::Point::new(center.x + corner.x, center.y + corner.y)
        };
        stage.drag(at("B2"), at("B4"), NONE);
        assert_eq!(refers.text().as_deref(), Some("=Sheet1!$B$2:$B$4"));
        stage.type_in("Name", "Counts");
        stage.accept();
        assert_eq!(stage.selection(), "E1 in E1");
        stage.text("=SUM(Counts)");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.shown("E1"), "16");
        stage.close();
    });
}

#[test]
fn a_list_is_sorted_and_filtered() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("B2");
        stage.execute(C::SortDescending);
        assert_eq!(["A2", "A3", "A4"].map(|at| stage.shown(at)), ["Plums", "Pears", "Apples"]);
        assert_eq!(stage.input("C3"), "=B3/2");
        stage.execute(C::Filter);
        let place = stage.control.grid().place_of(range("A1")).unwrap();
        stage.control.show_filter_menu(cell("A1"), place);
        settle();
        assert!(stage.control.is_filter_open());
        stage.control.close_filter_menu();
        settle();
        assert!(!stage.control.is_filter_open());
        stage.execute(C::CustomSort);
        assert_eq!(stage.title(), "Sort");
        stage.accept();
        assert_eq!(stage.shown("A2"), "Apples", "by the column of the active cell");
        stage.close();
    });
}

#[test]
fn a_sheet_is_protected_with_a_password() {
    run(|| {
        let stage = stage(&LIST);
        stage.execute(C::ProtectSheet);
        stage.type_in("Password (optional)", "secret");
        stage.accept();
        assert_eq!(stage.control.dialogs.borrow().len(), 2, "the passwords differ");
        stage.key(Key::Escape, NONE);
        stage.type_in("Reenter password", "secret");
        stage.accept();
        assert!(!stage.control.has_dialog());
        stage.select("B2");
        stage.text("9");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.shown("B2"), "8");
        stage.control.close_dialogs();
        stage.control.grid().cancel_edit();
        assert!(!stage.execute(C::Bold));

        stage.execute(C::ProtectSheet);
        stage.type_in("Password", "Secret");
        stage.accept();
        assert_eq!(stage.control.dialogs.borrow().len(), 2);
        stage.key(Key::Escape, NONE);
        stage.type_in("Password", "secret");
        stage.accept();
        assert!(!stage.control.has_dialog());
        assert!(stage.execute(C::Bold));
        stage.close();
    });
}

#[test]
fn a_file_is_encrypted_with_a_password() {
    run(|| {
        let stage = stage(&LIST);
        let is_on = || stage.control.status().unwrap().is_checked(C::EncryptWithPassword);
        stage.execute(C::EncryptWithPassword);
        stage.type_in("Password", "secret");
        stage.accept();
        assert_eq!(stage.control.dialogs.borrow().len(), 2, "the passwords differ");
        stage.key(Key::Escape, NONE);
        stage.type_in("Reenter password", "secret");
        stage.accept();
        assert!(is_on() && stage.session.read(|document| document.is_modified()));

        let folder = std::env::temp_dir().join(format!("ferroui-password-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Secret.xlsx");
        std::fs::write(&path, stage.session.to_bytes(FileFormat::default()).unwrap()).unwrap();
        stage.session.saved_to(None);
        stage.session.open(Workbook::default(), Source::default(), None);
        assert!(!is_on());
        stage.control.open_path(&path);
        settle();
        assert_eq!(stage.title(), "Password");
        stage.type_in("Password", "Secret");
        stage.accept();
        assert_eq!(stage.control.dialogs.borrow().len(), 2, "another password");
        stage.key(Key::Escape, NONE);
        stage.type_in("Password", "secret");
        stage.accept();
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.shown("A2"), "Plums");
        assert!(is_on() && !stage.session.read(|document| document.is_modified()));

        // Without a password the file is as it was.
        stage.execute(C::EncryptWithPassword);
        stage.accept();
        assert!(!is_on());
        assert!(stage.session.to_bytes(FileFormat::default()).unwrap().starts_with(b"PK"));
        std::fs::remove_dir_all(&folder).unwrap();
        stage.close();
    });
}

#[test]
fn worksheets_are_changed_only_without_protection() {
    run(|| {
        let stage = stage(&LIST);
        stage.execute(C::ProtectWorkbook);
        stage.accept();
        let count = || stage.session.read_workbook(|workbook| workbook.sheets().len());
        stage.execute(C::InsertSheet);
        assert_eq!(count(), 1);
        stage.control.close_dialogs();
        stage.execute(C::ProtectWorkbook);
        stage.execute(C::InsertSheet);
        assert_eq!(count(), 2);
        stage.execute(C::HideSheet);
        stage.execute(C::UnhideSheet);
        assert_eq!(stage.title(), "Unhide");
        stage.accept();
        assert!(!stage.control.has_dialog());
        stage.execute(C::DeleteSheet);
        stage.accept();
        assert_eq!(count(), 1);
        stage.close();
    });
}

#[test]
fn a_list_is_filtered_by_a_range_of_criteria() {
    run(|| {
        let stage = stage(&[("A1", "Name"), ("A2", "b"), ("A3", "a"), ("A4", "b"), ("C1", "Name"), ("C2", "b")]);
        stage.select("A2");
        stage.execute(C::AdvancedFilter);
        assert_eq!(stage.field::<TextBox>("List range").text().unwrap(), "$A$1:$A$4");
        assert!(!stage.field::<TextBox>("Copy to").is_enabled());
        stage.type_in("Criteria range", "$C$1:$C$2");
        stage.accept();
        let hidden = || {
            let rows = |_: &_, sheet: &ferroui_spreadsheet_core::Worksheet| {
                (0..6).filter(|row| sheet.rows.get(*row).is_hidden).collect()
            };
            stage.session.read_sheet::<Vec<u32>>(rows).unwrap()
        };
        assert_eq!(hidden(), [2]);
        stage.execute(C::ClearFilter);
        assert!(hidden().is_empty() && !stage.control.status().unwrap().is_enabled(C::ClearFilter));
        // The dialog still knows the criteria. A copy has each value once.
        stage.execute(C::AdvancedFilter);
        assert_eq!(stage.field::<TextBox>("Criteria range").text().unwrap(), "$C$1:$C$2");
        stage.press_named("Copy to another location");
        stage.press_named("Unique records only");
        stage.type_in("Copy to", "E1");
        stage.accept();
        assert_eq!(stage.grid_of("E1:E3"), ["Name", "b", ""]);
        stage.close();
    });
}

#[test]
fn selected_worksheets_are_edited_at_once() {
    run(|| {
        let stage = stage(&LIST);
        stage.execute(C::InsertSheet);
        stage.execute(C::InsertSheet);
        let sheets = stage.session.read_workbook(|workbook| workbook.sheets().map(|sheet| sheet.id).collect::<Vec<_>>());
        let tabs = stage.control.sheet_tabs();
        // A name is typed in the place of its tab only.
        tabs.begin_rename(sheets[1]);
        settle();
        let press = |at: usize, keys: ferroui_base::input::RawInputModifiers| {
            let place = tabs.sheet_state(sheets[at]).unwrap().2.center();
            stage.click_at(ferroui_base::Visual::translate_point(tabs, place, &stage.window).unwrap(), keys);
        };
        let group = || stage.session.grouped_sheets();
        press(0, NONE);
        press(2, CONTROL);
        assert_eq!((group(), stage.session.active_sheet()), (vec![sheets[0], sheets[2]], sheets[0]));
        press(2, CONTROL);
        assert_eq!(group(), [sheets[0]]);
        press(1, SHIFT);
        assert_eq!(group(), sheets[..2]);
        // What is typed and formatted is in both, and undone in both.
        stage.select("E5");
        stage.control.grid().focus_cells();
        stage.text("12");
        stage.key(Key::Enter, NONE);
        stage.select("E5");
        stage.execute(C::Bold);
        stage.execute(C::InsertRows);
        let shown = |sheet: usize, at: &str| {
            stage.session.read_workbook(|workbook| {
                let style = &workbook.sheet(sheets[sheet]).unwrap().cells;
                let is_bold = workbook.styles.get(style.style(cell(at))).font.bold;
                (style.value(cell(at)), is_bold)
            })
        };
        let twelve = (ferroui_spreadsheet_core::CellValue::Number(12.0), true);
        let nothing = (ferroui_spreadsheet_core::CellValue::Empty, false);
        assert_eq!([shown(0, "E6"), shown(1, "E6"), shown(2, "E6")], [twelve.clone(), twelve.clone(), nothing.clone()]);
        stage.execute(C::Undo);
        assert_eq!([shown(0, "E5"), shown(1, "E5")], [twelve.clone(), twelve]);
        // Toggles are the same in all of them.
        stage.session.change_view(|view| view.show_grid_lines = false);
        stage.execute(C::ShowGridlines);
        let lines = |at: usize| stage.session.read_workbook(|workbook| workbook.sheet(sheets[at]).unwrap().view.show_grid_lines);
        assert_eq!((lines(0), lines(1)), (true, true));
        // What belongs to one worksheet has to wait.
        let status = stage.control.status().unwrap();
        assert!(!status.is_enabled(C::InsertTable) && !status.is_enabled(C::SortAscending) && status.is_enabled(C::Italic));
        // Cells of one are copied into the others.
        press(1, NONE);
        assert_eq!((group().len(), stage.session.active_sheet()), (2, sheets[1]));
        press(0, NONE);
        assert_eq!((group().len(), stage.session.active_sheet()), (2, sheets[0]));
        stage.select("A1:B2");
        assert_eq!(stage.session.active_sheet(), sheets[0]);
        stage.execute(C::FillAcrossSheets);
        stage.accept();
        assert_eq!(shown(1, "A2"), shown(0, "A2"));
        assert_ne!(shown(1, "A2"), nothing);
        // Keys select more, and every one is given up with a press on a tab.
        stage.key(Key::PageDown, CONTROL | SHIFT);
        stage.key(Key::PageDown, CONTROL | SHIFT);
        assert_eq!((group(), stage.session.active_sheet()), (sheets.clone(), sheets[2]));
        assert!(!stage.control.status().unwrap().is_enabled(C::DeleteSheet));
        press(1, NONE);
        assert_eq!(group(), [sheets[1]]);
        press(2, CONTROL);
        stage.execute(C::DeleteSheet);
        stage.accept();
        assert_eq!(stage.session.read_workbook(|workbook| workbook.sheets().len()), 1);
        stage.close();
    });
}

#[test]
fn rules_come_from_the_dialog() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("B2:B4");
        let rules = || stage.session.read_sheet(|_, sheet| sheet.conditional_formats.to_vec()).unwrap();
        stage.execute(C::NewFormatRule);
        stage.accept();
        assert_eq!(stage.control.dialogs.borrow().len(), 2, "a value is missing");
        stage.key(Key::Escape, NONE);
        stage.type_in("Value", "4");
        stage.type_in("and", "=MAX($B$2:$B$4)");
        stage.accept();
        let kinds = rules();
        assert!(
            matches!(&kinds[..], [rule] if matches!(rule.kind, ConditionKind::Value { .. }) && rule.ranges == [range("B2:B4")])
        );

        stage.execute(C::ManageFormatRules);
        stage.press_named("New Rule…");
        for (kind, style) in [(0, 0), (0, 1), (0, 2), (0, 3), (2, 0), (3, 0), (4, 0)] {
            if stage.title() == "Conditional Formatting Rules Manager" {
                stage.press_named("New Rule…");
            }
            stage.choose("Rule type", kind);
            if kind == 0 {
                stage.choose("Format style", style);
            }
            stage.accept();
            assert_eq!(stage.title(), "Conditional Formatting Rules Manager");
        }
        let kinds = rules();
        assert_eq!(kinds.len(), 8);
        assert!(kinds.iter().any(|rule| matches!(&rule.kind, ConditionKind::IconSet(set) if set.thresholds.len() == 3)));
        assert!(kinds.iter().any(|rule| matches!(&rule.kind, ConditionKind::ColorScale(stops) if stops.len() == 2)));
        stage.press_named("Edit Rule…");
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.title(), "Conditional Formatting Rules Manager");
        stage.press_named("Delete Rule");
        assert_eq!(rules().len(), 7);
        stage.close();
    });
}

#[test]
fn a_chart_is_made_and_changed() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("A1:B4");
        assert!(stage.execute(C::InsertChart));
        stage.accept();
        assert_eq!(stage.drawings(), 1);
        let chart = || {
            stage
                .session
                .read_sheet(|_, sheet| sheet.drawings.first().and_then(crate::charts::chart_of))
                .flatten()
                .expect("a chart")
        };
        assert_eq!(chart().series().count(), 1);
        assert_eq!(stage.control.grid().selected_drawings().len(), 1);
        stage.execute(C::ChartLegend);
        assert!(chart().chart.legend.is_some());
        stage.execute(C::ChartTitle);
        stage.type_in("Title", "Fruit of the day");
        stage.accept();
        assert!(chart().chart.title.is_some());
        stage.execute(C::SelectChartData);
        stage.type_in("Series name", "Typed");
        stage.type_in("Series values", "=Sheet1!$C$2:$C$4");
        stage.accept();
        assert!(!stage.control.has_dialog());
        let space = chart();
        let (_, series) = space.series().next().unwrap();
        assert_eq!(series.values.formula.as_deref(), Some("Sheet1!$C$2:$C$4"));
        assert_eq!(series.name().as_deref(), Some("Typed"));
        stage.execute(C::ChartAxisTitles);
        stage.type_in("Values (vertical)", "Coins");
        stage.accept();
        assert!(stage.execute(C::ChangeChartType));
        stage.accept();
        for kind in ChartKind::ALL.iter().chain(ChartKind::EXTENDED) {
            stage.control.change_chart("Kind", |editor| {
                editor.set_kind(*kind);
            });
            settle();
            let known = stage.session.read_sheet(|_, sheet| crate::charts::kind_of(&sheet.drawings[0])).flatten();
            assert!(!kind.is_extended() || known == Some(*kind), "{known:?} in place of {kind:?}");
        }
        stage.execute(C::DeleteDrawings);
        assert_eq!(stage.drawings(), 0);
        stage.close();
    });
}

#[test]
fn shapes_are_drawn_grouped_and_written() {
    run(|| {
        let stage = stage(&LIST);
        for form in ["rect", "ellipse", "line"] {
            stage.control.insert_shape(form);
        }
        let ids: Vec<u32> =
            stage.session.read_sheet(|_, sheet| sheet.drawings.iter().map(|drawing| drawing.id).collect()).unwrap();
        assert_eq!(ids.len(), 3);
        stage.control.grid().select_drawings(&ids);
        settle();
        stage.execute(C::GroupDrawings);
        assert_eq!(stage.drawings(), 1);
        stage.execute(C::UngroupDrawings);
        assert_eq!(stage.drawings(), 3);
        let first = stage.session.read_sheet(|_, sheet| sheet.drawings[0].id).unwrap();
        stage.control.grid().select_drawings(&[first]);
        stage.execute(C::EditDrawingText);
        assert!(stage.control.grid().is_typing_in_shape() && !stage.control.has_dialog());
        stage.close();
    });
}

#[test]
fn every_command_runs_in_some_states() {
    run_commands(3);
}

/// The same in all states, for when there is time for it.
#[test]
#[ignore = "takes long"]
fn every_command_runs_anywhere() {
    run_commands(1);
}

/// Every command, and every dialog accepted as it opens, on several kinds of workbooks. Of these,
/// each command meets one of so many.
fn run_commands(one_of: usize) {
    run(move || {
        type Prepare = fn(&Stage<SpreadsheetEditor>);
        let states: [(&[(&str, &str)], Prepare); 10] = [
            (&[], |_| {}),
            (&LIST, |stage| stage.select("A1:C4")),
            (&LIST, |stage| {
                stage.select("B3");
                stage.execute(C::InsertTable);
                stage.accept();
            }),
            (&LIST, |stage| stage.select("A2,B3:C4,E1:E3000")),
            (&LIST, |stage| stage.select("A1:XFD1048576")),
            (&LIST, |stage| {
                stage.select("A1:B4");
                stage.control.insert_chart(ChartKind::ALL[0]);
            }),
            (&SALES, |stage| stage.make_pivot(&["Region", "Product"])),
            (&SALES, |stage| {
                stage.make_pivot(&["Region", "Product", "Units"]);
                stage.select("A5");
            }),
            (&SALES, |stage| {
                stage.make_pivot(&["Product", "Units", "Price"]);
                stage.select("B4:B5");
            }),
            (&LIST, |stage| {
                stage.select("XFC1048570:XFD1048576");
                stage.text("x");
                stage.key(Key::Enter, CONTROL);
            }),
        ];
        // What opens a window of the system, or waits for one.
        let left_out = [C::Open, C::Save, C::SaveAs, C::SaveAsPicture, C::InsertPicture, C::Print, C::ExportPdf, C::OpenLink];
        // One window for all of them, as it takes longer to open than all that is done in it.
        let mut stage = stage(&[]);
        for (at, (cells, prepare)) in states.into_iter().enumerate() {
            let commands = C::ALL.iter().copied().filter(|command| !left_out.contains(command)).enumerate();
            for command in commands.filter(|(number, _)| (number + at) % one_of == 0).map(|(_, command)| command) {
                stage.session = session_with(cells);
                stage.control.set_session(Some(&stage.session));
                stage.control.focus_cells();
                settle();
                prepare(&stage);
                stage.execute(command);
                let mut questions = 0;
                while stage.control.has_dialog() && questions < 4 {
                    stage.accept();
                    questions += 1;
                    if stage.control.dialogs.borrow().len() > 1 {
                        stage.key(Key::Escape, NONE);
                    }
                }
                stage.control.close_dialogs();
                stage.control.grid().cancel_edit();
                // What came out can be written and read, and taken back.
                if stage.session.read(|document| document.is_modified()) {
                    let written = stage.session.to_bytes(FileFormat::default());
                    let written = written.unwrap_or_else(|error| panic!("{}: {error}", command.name()));
                    ferroui_spreadsheet_xlsx::read(written).unwrap_or_else(|error| panic!("{}: {error}", command.name()));
                }
                while stage.session.undo() {}
                settle();
            }
        }
        stage.close();
    });
}

#[test]
fn texts_are_found_and_replaced() {
    run(|| {
        let stage = stage(&LIST);
        stage.key(Key::H, CONTROL);
        let bar = stage.control.search_bar().clone();
        assert!(bar.is_visible());
        bar.set_text("ears");
        assert!(bar.find(false));
        assert_eq!(stage.selection(), "A4 in A4");
        bar.set_replacement("each");
        bar.replace(true);
        settle();
        assert_eq!(stage.shown("A4"), "Peach");
        stage.key(Key::Z, CONTROL);
        bar.close();
        assert!(!bar.is_visible());
        stage.close();
    });
}

#[test]
fn a_number_format_is_chosen() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("C2:C4");
        stage.key(Key::D1, CONTROL);
        assert_eq!(stage.title(), "Format Cells");
        stage.accept();
        assert_eq!(stage.shown("C2"), "1.5", "nothing was chosen");
        stage.key(Key::D5, CONTROL | SHIFT);
        assert_eq!(stage.shown("C2"), "150%");
        stage.control.set_number_format("#,##0.00");
        settle();
        assert_eq!(stage.shown("C2"), "1.50");
        let value = stage.session.read_sheet(|_, sheet| sheet.cells.value(cell("C2"))).unwrap();
        assert!(matches!(value, CellValue::Number(number) if number == 1.5));
        stage.close();
    });
}

#[test]
fn drawings_are_not_lost_by_a_workbook_of_another_program() {
    run(|| {
        let stage = stage(&[]);
        stage.control.insert_shape("roundRect");
        let bytes = stage.session.to_bytes(FileFormat::default()).unwrap();
        stage.session.open_bytes(bytes, None).unwrap();
        settle();
        let content = stage.session.read_sheet(|_, sheet| matches!(sheet.drawings[0].content, DrawingContent::Other(_)));
        assert_eq!(content, Some(true));
        let _: Ref<Control> = stage.control.clone().upcast();
        let _ = all_of::<ToggleButton>(&stage.window.clone().upcast::<Visual>());
        stage.close();
    });
}

// Pivot tables

#[test]
fn a_pivot_table_is_made_of_a_list() {
    run(|| {
        let stage = stage(&SALES);
        let list = stage.control.pivot_field_list().clone();
        assert!(!list.is_visible());
        stage.make_pivot(&["Region", "Units"]);
        assert!(list.is_visible());
        assert_eq!(stage.grid_of("A3:B7"), ["Row Labels|Sum of Units", "East|2", "North|7", "South|6", "Grand Total|15"]);
        assert_eq!(list.area_names(), [vec![], vec![], vec!["Region"], vec!["Sum of Units"]]);
        // More fields go inside, and the table grows.
        stage.check_field("Product");
        assert_eq!(stage.grid_of("A4:B6"), ["East|2", "Tea|2", "North|7"]);
        stage.check_field("Region");
        assert_eq!(stage.grid_of("A4:B7"), ["Coffee|3", "Juice|1", "Tea|11", "Grand Total|15"]);
        // All of it is taken back in steps.
        stage.execute(C::Undo);
        assert_eq!(stage.shown("A4"), "East");
        assert_eq!(list.area_names()[2], ["Region", "Product"]);
        // The list goes with the active cell, and by its command.
        stage.select("F20");
        assert!(!list.is_visible());
        stage.select("A4");
        assert!(list.is_visible());
        stage.execute(C::PivotFields);
        assert!(!list.is_visible());
        stage.execute(C::PivotFields);
        assert!(list.is_visible());
        // Cells that a formula takes are not in the way, but others are asked about.
        stage.session.edit("Type", None, |workbook| {
            let sheet = workbook.active_sheet;
            workbook.sheet_mut(sheet).unwrap().cells.set_value(cell("C5"), &CellValue::Number(1.0));
            Ok(())
        });
        stage.control.change_pivot("Columns", |table, cache| {
            table.add_to_axis(cache, ferroui_spreadsheet_core::pivot::AxisField::Field(1), false, 0);
            Ok(())
        });
        settle();
        assert_eq!(stage.title(), "Replace Cells");
        assert_eq!(stage.shown("B3"), "Sum of Units");
        stage.accept();
        assert_eq!(
            stage.grid_of("A3:E5"),
            ["Sum of Units|Column Labels|||", "Row Labels|Coffee|Juice|Tea|Grand Total", "East|||2|2"]
        );
        stage.close();
    });
}

#[test]
fn fields_are_dragged_between_the_areas() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        let list = stage.control.pivot_field_list().clone();
        let origin = list.translate_point(ferroui_base::Point::default(), &stage.window).unwrap();
        let to_window = |at: ferroui_base::Point| ferroui_base::Point::new(at.x + origin.x, at.y + origin.y);
        let area = |index: usize| to_window(list.area_place(index).unwrap().center());
        // "Product" goes from the list to the columns.
        let product = list.field_places()[1];
        stage.drag_plain(to_window(ferroui_base::Point::new(product.x + 60.0, product.center().y)), area(1));
        assert_eq!(list.area_names(), [vec![], vec!["Product"], vec!["Region"], vec!["Sum of Units"]]);
        assert_eq!(stage.grid_of("A4:E5"), ["Row Labels|Coffee|Juice|Tea|Grand Total", "East|||2|2"]);
        // "Region" goes from the rows to the filters.
        let chip = list.area_place(2).unwrap();
        stage.drag_plain(to_window(ferroui_base::Point::new(chip.center().x, chip.y + 12.0)), area(0));
        assert_eq!(list.area_names()[0], ["Region"]);
        assert_eq!(stage.grid_of("A1:B1"), ["Region|(All)"]);
        // What is dropped outside of the list is taken away.
        let chip = list.area_place(1).unwrap();
        stage.drag_plain(
            to_window(ferroui_base::Point::new(chip.center().x, chip.y + 12.0)),
            ferroui_base::Point::new(300.0, 400.0),
        );
        assert_eq!(list.area_names()[1], [""; 0]);
        // A short press is no drag.
        let undone = || stage.session.read(|document| document.undo_names().count());
        let before = undone();
        stage.click_at(to_window(ferroui_base::Point::new(chip.center().x, chip.y + 12.0)), NONE);
        assert_eq!(undone(), before);

        // Changes wait for the update.
        list.defer_check().set_is_checked(Some(true));
        stage.check_field("Price");
        stage.check_field("Product");
        assert_eq!(list.area_names()[3], ["Sum of Units", "Sum of Price"]);
        assert_eq!(stage.shown("B3"), "");
        list.run_update();
        settle();
        assert_eq!(stage.grid_of("A3:C4"), ["Row Labels|Sum of Units|Sum of Price", "Coffee|3|20"]);
        list.defer_check().set_is_checked(Some(false));
        list.search_box().set_text(Some("pr"));
        settle();
        assert_eq!(list.field_places().len(), 2);
        stage.close();
    });
}

#[test]
fn items_are_sorted_filtered_grouped_and_closed() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Product", "Units"]);
        // The button in the cell of an item.
        stage.select("A4");
        assert_eq!(stage.grid_of("A4:B6"), ["East|2", "Tea|2", "North|7"]);
        let place = stage.control.grid().place_of(range("A4")).unwrap();
        stage.click_at(stage.at_grid(ferroui_base::Point::new(place.x + 7.0, place.center().y)), NONE);
        assert_eq!(stage.grid_of("A4:B5"), ["East|2", "North|7"]);
        stage.execute(C::ExpandItem);
        assert_eq!(stage.shown("A5"), "Tea");
        stage.execute(C::CollapseField);
        assert_eq!(stage.grid_of("A4:A7"), ["East", "North", "South", "Grand Total"]);

        // By a value, and by name.
        stage.select("B5");
        stage.execute(C::SortDescending);
        assert_eq!(stage.grid_of("A4:B6"), ["North|7", "South|6", "East|2"]);
        stage.select("A4");
        stage.execute(C::SortAscending);
        assert_eq!(stage.shown("A4"), "East");

        // The menu of the header has all fields of the rows.
        let place = stage.control.grid().place_of(range("A3")).unwrap();
        stage.control.show_pivot_filter(cell("A3"), place);
        settle();
        assert!(stage.control.is_filter_open());
        stage.control.check_filter_row(0, false);
        stage.control.accept_filter();
        settle();
        assert_eq!(stage.grid_of("A4:A6"), ["North", "South", "Grand Total"]);
        assert!(stage.control.status().unwrap().is_enabled(C::ClearPivotFilters));
        stage.execute(C::ClearPivotFilters);
        assert_eq!(stage.shown("A4"), "East");

        // Two items become a group with a field of its own.
        stage.select("A4:A5");
        stage.execute(C::GroupCells);
        assert_eq!(stage.grid_of("A4:A5"), ["Group1", "East"]);
        assert_eq!(stage.control.pivot_field_list().area_names()[2], ["Region2", "Region", "Product"]);
        stage.select("A4");
        stage.execute(C::UngroupCells);
        assert_eq!(stage.shown("A4"), "East");

        // The details of a value are a table on a new worksheet.
        stage.select("B4");
        let sheets = stage.session.read_workbook(|workbook| workbook.sheets().count());
        stage.execute(C::PivotDetails);
        assert_eq!(stage.session.read_workbook(|workbook| workbook.sheets().count()), sheets + 1);
        assert_eq!(stage.grid_of("A1:D2"), ["Region|Product|Units|Price", "East|Tea|2|11"]);
        stage.close();
    });
}

#[test]
fn conditions_and_settings_come_from_dialogs() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        stage.select("A4");
        stage.control.show_value_filter(0, 2);
        settle();
        assert_eq!(stage.title(), "Value Filter (Region)");
        stage
            .field::<ferroui_controls::NumericUpDown>("Value")
            .set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(5.0)));
        stage.accept();
        assert_eq!(stage.grid_of("A4:B6"), ["North|7", "South|6", "Grand Total|13"]);
        stage.control.show_label_filter(0, 6);
        settle();
        assert_eq!(stage.title(), "Label Filter (Region)");
        stage.type_in("Text", "st");
        stage.accept();
        assert_eq!(stage.grid_of("A4:B5"), ["East|2", "Grand Total|2"]);
        stage.execute(C::ClearPivotFilters);

        // The function of a value, and the name that goes with it.
        stage.select("B4");
        stage.execute(C::PivotFieldSettings);
        assert_eq!(stage.title(), "Value Field Settings");
        all_of::<ferroui_controls::ListBox>(&stage.card())[0].set_selected_index(3);
        settle();
        stage.accept();
        assert_eq!(stage.grid_of("B3:B5"), ["Max of Units", "2", "4"]);
        // A part of the total.
        stage.control.show_value_settings(0, 1);
        settle();
        let ways = all_of::<ComboBox>(&stage.card());
        ways.into_iter().find(|way| way.items().count() > 10).unwrap().set_selected_index(1);
        stage.accept();
        assert_eq!(stage.shown("B7"), "100.00%");

        stage.select("A4");
        stage.execute(C::PivotFieldSettings);
        stage.type_in("Custom Name", "Place");
        stage.accept();
        assert_eq!(stage.control.pivot_field_list().area_names()[2], ["Place"]);
        stage.execute(C::PivotOptions);
        stage.type_in("PivotTable Name", "Sales");
        stage.accept();
        assert_eq!(&*stage.control.active_pivot().unwrap().table().name, "Sales");
        // The source is a table or cells.
        stage.execute(C::ChangePivotSource);
        stage.type_in("Table/Range", "Sheet1!A1:D4");
        stage.accept();
        assert_eq!(stage.grid_of("A4:A6"), ["North", "South", "Grand Total"]);
        stage.execute(C::CalculatedField);
        stage.type_in("Name", "Total");
        stage.type_in("Formula", "= Units * Price");
        stage.accept();
        assert_eq!(stage.grid_of("A3:C4"), ["Row Labels|Max of Units|Sum of Total", "North|80.00%|210"]);
        stage.execute(C::MovePivot);
        stage.type_in("Location", "Sheet1!H3");
        stage.accept();
        assert_eq!(stage.shown("H3"), "Row Labels");
        assert_eq!(stage.shown("A1"), "Region");
        stage.execute(C::DeletePivot);
        assert_eq!(stage.shown("H3"), "");
        stage.close();
    });
}

#[test]
fn a_file_can_refresh_as_it_opens() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        let id = stage.control.active_pivot().unwrap().cache.id;
        for (refreshes, total) in [(false, "15"), (true, "111")] {
            stage.session.edit("Option", None, |workbook| {
                workbook.set_pivot_cache_options(id, true, refreshes);
                let data = workbook.sheet_named("Sheet1").unwrap().id;
                workbook.enter(data, &[range("C2")], cell("C2"), Entry { text: "100", now: 0.0 })
            });
            assert_eq!(stage.shown("B7"), "15");
            let saved = stage.session.to_bytes(FileFormat::default()).unwrap();
            stage.session.open_bytes(saved, None).unwrap();
            assert_eq!(stage.shown("B7"), total);
            assert!(!stage.session.read(|document| document.is_modified()));
        }
        stage.close();
    });
}

#[test]
fn a_click_on_a_result_writes_what_gets_it() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Product", "Units"]);
        let click = |at: &str| {
            let place = stage.control.grid().place_of(range(at)).unwrap();
            stage.click_at(stage.at_grid(place.center()), NONE);
        };
        stage.select("E4");
        stage.control.focus_cells();
        stage.text("=");
        click("B5");
        stage.text("*");
        // Cells without a result are cells.
        click("A12");
        stage.key(Key::Escape, NONE);
        stage.text("=");
        click("B5");
        stage.text("*2");
        stage.key(Key::Enter, NONE);
        let query = r#"=GETPIVOTDATA("Sum of Units",$A$3,"Region","East","Product","Tea")*2"#;
        assert_eq!((stage.input("E4").as_str(), stage.shown("E4").as_str()), (query, "4"));
        // The result is found where it goes.
        stage.select("A4");
        stage.execute(C::SortDescending);
        assert_eq!((stage.shown("B5").as_str(), stage.shown("E4").as_str()), ("1", "4"));
        stage.execute(C::PivotQueries);
        stage.select("E5");
        stage.control.focus_cells();
        stage.text("=");
        click("B5");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.input("E5"), "=B5");
        stage.close();
    });
}

#[test]
fn mistakes_are_marked_and_put_right_from_their_button() {
    run(|| {
        let stage = stage(&[("B2", "'12"), ("B3", "'13"), ("C2", "=1/0"), ("C3", "=C2+1")]);
        let grid = stage.control.grid().clone();
        stage.select("B5");
        assert_eq!((grid.problem(), grid.problem_button()), (None, None));
        stage.select("B2:B3");
        assert_eq!(grid.problem(), Some(Problem::NumberAsText));
        let place = grid.problem_button().expect("a button");
        let cells = grid.place_of(range("B2:B3")).unwrap();
        assert!(place.right() <= cells.x && place.y < cells.bottom());
        // Its menu is for all selected cells.
        let asked = std::rc::Rc::new(std::cell::Cell::new(None));
        let seen = asked.clone();
        let _requests = grid.requested(move |request| {
            if let crate::grid::GridRequest::Problem(problem) = request {
                seen.set(Some(*problem));
            }
        });
        stage.click_at(stage.at_grid(place.center()), NONE);
        assert_eq!((asked.get(), stage.selection().as_str()), (Some(Problem::NumberAsText), "B2 in B2:B3"));
        stage.press_entry(Problem::NumberAsText, "Convert to Number");
        assert_eq!(stage.control.summary_text(), "Average: 12.5     Count: 2     Sum: 25");
        assert_eq!(grid.problem(), None);

        stage.select("C3");
        let error = Problem::Error(ErrorKind::DivisionByZero);
        assert_eq!(grid.problem(), Some(error));
        stage.execute(C::TraceError);
        assert_eq!(grid.traces().len(), 1);
        assert!(grid.traces()[0].is_error);
        stage.press_entry(error, "Ignore Error");
        assert_eq!(grid.problem(), None);
        stage.select("C2");
        assert_eq!(grid.problem(), Some(error));
        stage.session.set_problem_rules(ProblemSet::NONE);
        settle();
        assert_eq!(grid.problem(), None);
        stage.close();
    });
}

#[test]
fn arrows_follow_formulas_and_lead_to_their_ends() {
    run(|| {
        let stage = stage(&[("B2", "1"), ("B3", "2"), ("D5", "=SUM(B2:B3)"), ("F9", "=D5*2")]);
        let grid = stage.control.grid().clone();
        stage.select("F9");
        let status = || stage.control.status().unwrap();
        assert!(status().is_enabled(C::TracePrecedents) && !status().is_enabled(C::RemoveArrows));
        stage.execute(C::TracePrecedents);
        stage.execute(C::TracePrecedents);
        assert_eq!(grid.traces().len(), 2);
        // A double click on an arrow goes to its other end.
        let (start, end) = (grid.place_of(range("D5")).unwrap().center(), grid.place_of(range("F9")).unwrap().center());
        let near = stage.at_grid(end + (start - end) * 0.2);
        stage.click_at(near, NONE);
        stage.click_at(near, NONE);
        assert_eq!(stage.selection(), "D5 in D5");
        assert!(stage.control.grid().edit_mode().is_none());
        stage.select("F9");
        assert!(stage.execute(C::RemovePrecedentArrows));
        assert_eq!(grid.traces().len(), 1);
        // An arrow goes with its formula.
        stage.key(Key::Delete, NONE);
        assert_eq!(grid.traces(), []);
        stage.select("B2");
        assert!(stage.execute(C::TraceDependents));
        assert!(stage.execute(C::RemoveArrows) && !status().is_enabled(C::RemoveArrows));
        stage.close();
    });
}

#[test]
fn a_formula_is_evaluated_step_by_step() {
    run(|| {
        let stage = stage(&[("A1", "2"), ("B1", "=A1*3"), ("C1", "=B1+1")]);
        stage.select("C1");
        stage.execute(C::EvaluateFormula);
        let texts = || {
            let runs = |block: Ref<TextBlock>| {
                let inlines = block.inlines().filter(|inlines| !inlines.is_empty())?;
                let texts = inlines.to_vec().into_iter().filter_map(|inline| inline.cast::<Run>());
                Some(texts.filter_map(|run| run.text()).collect::<String>())
            };
            all_of::<TextBlock>(&stage.card())
                .into_iter()
                .filter_map(|block| runs(block.clone()).or_else(|| block.text()))
                .collect::<Vec<_>>()
        };
        let shows = |text: &str| texts().iter().any(|known| known == text);
        assert!(shows("B1+1") && shows("Sheet1!$C$1"), "{:?}", texts());
        stage.press_named("Step In");
        assert!(shows("B1+1") && shows("A1*3"), "{:?}", texts());
        for _ in 0..2 {
            stage.press_named("Evaluate");
        }
        assert!(shows("6") && shows("B1+1"), "{:?}", texts());
        stage.press_named("Step Out");
        assert!(shows("6+1"), "{:?}", texts());
        stage.press_named("Evaluate");
        assert!(shows("7"), "{:?}", texts());
        stage.press_named("Restart");
        assert!(shows("B1+1"), "{:?}", texts());
        stage.key(Key::Escape, NONE);
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.input("C1"), "=B1+1");
        stage.close();
    });
}

#[test]
fn error_checking_goes_through_the_worksheet() {
    run(|| {
        let stage = stage(&[("A1", "'5"), ("B1", "=A2*2"), ("B2", "=A3*3"), ("B3", "=A4*2"), ("D4", "=1/0")]);
        stage.select("C1");
        stage.execute(C::ErrorChecking);
        assert_eq!(stage.selection(), "B2 in B2");
        stage.press_named("Copy Formula from Above");
        assert_eq!((stage.input("B2").as_str(), stage.selection().as_str()), ("=A3*2", "D4 in D4"));
        stage.press_named("Next");
        assert_eq!(stage.selection(), "A1 in A1");
        stage.press_named("Previous");
        assert_eq!(stage.selection(), "D4 in D4");
        stage.press_named("Ignore Error");
        assert_eq!(stage.selection(), "A1 in A1");
        stage.press_named("Convert to Number");
        assert!(all_of::<TextBlock>(&stage.card()).iter().any(|text| text.text().is_some_and(|text| text.contains("completed"))));
        stage.accept();
        assert!(!stage.control.has_dialog());
        // What was ignored can be shown again.
        stage.execute(C::ErrorCheckingOptions);
        stage.press_named("Reset Ignored Errors");
        stage.accept();
        stage.press_named("Formulas which omit cells in a region");
        stage.accept();
        stage.select("D4");
        assert_eq!(stage.control.grid().problem(), Some(Problem::Error(ErrorKind::DivisionByZero)));
        assert!(!stage.session.problem_rules().contains(Problem::OmittedCells));
        stage.close();
    });
}

#[test]
fn scenarios_are_managed_in_dialogs() {
    run(|| {
        let stage = stage(&[("B1", "100"), ("B2", "3"), ("B3", "=B1*B2")]);
        stage.select("B1:B2");
        stage.execute(C::ScenarioManager);
        for (name, values) in [("Best", ["200", "4"]), ("Worst", ["50", "2"])] {
            stage.press_named("Add…");
            stage.type_in("Scenario name", name);
            assert_eq!(stage.field::<TextBox>("Changing cells").text().as_deref(), Some("B1:B2"));
            stage.accept();
            assert_eq!(stage.title(), "Scenario Values");
            stage.type_in("B1", values[0]);
            stage.type_in("B2", values[1]);
            stage.accept();
            assert_eq!(stage.title(), "Scenario Manager");
        }
        // The new one is chosen.
        stage.accept();
        assert_eq!((stage.shown("B3").as_str(), stage.title().as_str()), ("100", "Scenario Manager"));
        stage.press_named("Summary…");
        assert_eq!(stage.field::<TextBox>("Result cells").text().as_deref(), Some("B3"));
        stage.accept();
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.grid_of("C3:F3"), ["|Current Values:|Best|Worst"]);
        let table = stage.grid_of("C4:F9").join("\n");
        assert!(table.contains("$B$1|50|200|50") && table.contains("$B$3|100|800|100"), "{table}");
        stage.close();
    });
}

#[test]
fn texts_are_typed_into_shapes() {
    run(|| {
        let stage = stage(&LIST);
        stage.control.insert_shape("rect");
        settle();
        let grid = stage.control.grid().clone();
        let text = || {
            let text = stage.session.read_sheet(|_, sheet| object_of(&sheet.drawings[0]).and_then(|object| object.text()));
            text.flatten().unwrap()
        };
        let looks = || {
            let body = text();
            let runs = body.paragraphs.iter().flat_map(|paragraph| &paragraph.runs);
            runs.map(|run| format!("{}{}", run.text, if run.properties.bold == Some(true) { "*" } else { "" }))
                .collect::<Vec<_>>()
        };
        // What is typed goes into the selected shape.
        stage.text("One two");
        assert!(grid.is_typing_in_shape() && grid.shape_view().is_focused());
        assert_eq!((text().text().as_str(), stage.input("A1").as_str()), ("One two", LIST[0].1));
        stage.key(Key::Left, CONTROL | SHIFT);
        assert!(stage.execute(C::Bold) && stage.control.status().unwrap().is_checked(C::Bold));
        assert_eq!(looks(), ["One ", "two*"]);
        // Without a selection a format is for what is typed next.
        stage.key(Key::Home, NONE);
        assert!(!stage.control.status().unwrap().is_checked(C::Bold));
        stage.key(Key::B, CONTROL);
        stage.text("x");
        assert_eq!(looks(), ["x*", "One ", "two*"]);
        stage.key(Key::Back, NONE);
        stage.key(Key::End, NONE);
        stage.key(Key::Enter, NONE);
        stage.text("end");
        assert_eq!(text().text(), "One two\nend");
        // All that was typed in one place is one step.
        stage.key(Key::Z, CONTROL);
        assert_eq!(text().text(), "One two");
        stage.key(Key::Y, CONTROL);
        assert_eq!(text().text(), "One two\nend");

        // A copied text keeps its look.
        stage.key(Key::Home, CONTROL);
        stage.key(Key::Right, CONTROL);
        stage.key(Key::End, SHIFT);
        stage.key(Key::C, CONTROL);
        stage.key(Key::End, CONTROL);
        stage.key(Key::V, CONTROL);
        settle();
        assert_eq!(looks(), ["One ", "two*", "endtwo*"]);
        assert_eq!(text().text(), "One two\nendtwo");

        // What an input method has is seen, and it is in the workbook when it is finished.
        let client = grid.shape_view().text_client().unwrap();
        client.set_preedit_text(Some("に"));
        client.set_preedit_text(Some("にほ"));
        assert_eq!(client.surrounding_text(), "endtwoにほ");
        client.set_preedit_text(None);
        assert_eq!(text().text(), "One two\nendtwo");
        stage.text("日");
        assert_eq!(text().text(), "One two\nendtwo日");
        assert!(client.cursor_rectangle().height > 10.0);

        stage.key(Key::Escape, NONE);
        assert!(!grid.is_typing_in_shape() && !grid.selected_drawings().is_empty());
        stage.key(Key::Escape, NONE);
        assert!(grid.selected_drawings().is_empty());
        stage.close();
    });
}

#[test]
fn a_click_puts_the_caret_into_a_text() {
    run(|| {
        let stage = stage(&[]);
        stage.control.insert_shape("rect");
        stage.text("Plums and pears");
        let grid = stage.control.grid().clone();
        let id = grid.selected_drawings()[0];
        let (first, last) = grid.caret_line().unwrap();
        let at = stage.at_grid(ferroui_base::Point::new(first.x - 4.0, (first.y + last.y) / 2.0));
        stage.key(Key::Escape, NONE);
        stage.key(Key::Escape, NONE);
        // On the text it is a caret, and beside it the shape is moved.
        stage.click_at(at, NONE);
        assert!(grid.is_typing_in_shape() && grid.selected_drawings() == [id]);
        stage.click_at(at, NONE);
        let caret = grid.shape_caret().unwrap();
        assert_eq!(caret.range().end.offset - caret.range().start.offset, 5);
        let before = grid.bounds_of_drawing(id).unwrap();
        let edge = stage.at_grid(ferroui_base::Point::new(before.x + 20.0, before.y + 1.0));
        stage.drag_plain(edge, ferroui_base::Point::new(edge.x + 50.0, edge.y + 30.0));
        let after = grid.bounds_of_drawing(id).unwrap();
        assert!(!grid.is_typing_in_shape() && (after.x - before.x - 50.0).abs() < 1.0, "{before:?} {after:?}");
        stage.click_at(stage.at_grid(ferroui_base::Point::new(before.right() + 200.0, before.y)), NONE);
        assert!(grid.selected_drawings().is_empty());
        stage.close();
    });
}

/// Knows two wrong words.
#[derive(Default)]
struct TestChecker(std::cell::RefCell<Vec<String>>);

impl ferroui_base::platform::ISpellChecker for TestChecker {
    fn check_spelling(&self, text: Rc<[u16]>, _: Option<&str>, completion: ferroui_base::platform::SpellCheckCompletion) {
        let text = String::from_utf16_lossy(&text);
        let words = ["teh", "recieved"].into_iter().filter(|word| !self.0.borrow().iter().any(|known| known == word));
        let mut errors = Vec::new();
        for word in words {
            for (at, _) in text.match_indices(word) {
                let start = text[..at].encode_utf16().count();
                errors.push(ferroui_base::platform::SpellingError::new(start, word.len()));
            }
        }
        completion(errors);
    }

    fn suggestions(&self, word: &str, _: Option<&str>) -> Vec<String> {
        vec![if word == "teh" { "the" } else { "received" }.to_owned(), "other".to_owned()]
    }

    fn ignore_word(&self, word: &str) {
        self.0.borrow_mut().push(word.to_owned());
    }

    fn add_to_dictionary(&self, word: &str) {
        self.ignore_word(word);
    }
}

#[test]
fn the_spelling_is_checked_in_cells_notes_and_shapes() {
    run(|| {
        let cells = [("A1", "Zażółć teh teh"), ("B2", "fine"), ("C3", "I recieved it it"), ("D4", "=\"teh\""), ("A5", "teh end")];
        let stage = stage(&cells);
        stage.execute(C::Spelling);
        let has_checker = ferroui_base::platform::spell_checker().is_some();
        assert_eq!((stage.title().as_str(), has_checker), ("Spelling", false));
        stage.press_named("OK");
        ferroui_base::platform::register_spell_checker(Rc::new(TestChecker::default()));
        stage.control.insert_shape("rect");
        stage.text("teh plan");
        stage.key(Key::Enter, NONE);
        stage.text("we recieved");
        stage.session.edit("Note", None, |workbook| {
            let sheet = workbook.active_sheet;
            let note = ferroui_spreadsheet_core::worksheet::Comment { text: "see teh note".into(), ..Default::default() };
            workbook.set_comment(sheet, cell("B2"), Some(note))
        });
        stage.control.grid().select_drawings(&[]);
        stage.select("B1");
        stage.execute(C::Spelling);
        let word = || stage.field::<TextBox>("Change to").text().unwrap_or_default();

        // It begins at the active cell, and a formula is not looked at.
        assert_eq!((stage.selection().as_str(), word().as_str()), ("B2 in B2", "the"));
        stage.press_named("Change");
        assert_eq!((stage.selection().as_str(), word().as_str()), ("C3 in C3", "received"));
        stage.press_named("Ignore Once");
        // A word that is there twice goes with the space before it.
        assert_eq!((word().as_str(), stage.input("C3").as_str()), ("", "I recieved it it"));
        stage.press_named("Change");
        assert_eq!((stage.input("C3").as_str(), stage.selection().as_str()), ("I recieved it", "A5 in A5"));
        stage.type_in("Change to", "THE");
        stage.press_named("Change All");
        // The next wrong word is in the shape. All others have been changed.
        assert_eq!((stage.input("A5").as_str(), stage.input("A1").as_str()), ("THE end", "Zażółć THE THE"));
        assert_eq!(stage.control.grid().selected_drawings().len(), 1);
        stage.press_named("Ignore All");
        assert!(stage.title() == "Spelling" && stage.control.has_dialog());
        stage.press_named("OK");
        assert!(!stage.control.has_dialog());
        let (note, text) = stage
            .session
            .read_sheet(|_, sheet| {
                let text = object_of(&sheet.drawings[0]).and_then(|object| object.text()).unwrap();
                (sheet.comments[&cell("B2")].text.text.to_string(), text.text())
            })
            .unwrap();
        assert_eq!((note.as_str(), text.as_str()), ("see the note", "THE plan\nwe recieved"));

        assert!(stage.execute(C::WorkbookStatistics) && stage.title() == "Workbook Statistics");
        stage.close();
    });
}

impl Stage<SpreadsheetEditor> {
    #[track_caller]
    fn slicer(&self, name: &str) -> u32 {
        let drawings = self.session.read_sheet(|_, sheet| sheet.drawings.clone()).unwrap();
        let names: Vec<&str> = drawings.iter().map(|drawing| &*drawing.name).collect();
        drawings.iter().find(|drawing| &*drawing.name == name).unwrap_or_else(|| panic!("{name} is not in {names:?}")).id
    }

    /// The items of a slicer, those that are left out in brackets.
    #[track_caller]
    fn items_of(&self, name: &str) -> String {
        let painted = self.control.grid().painted_slicer(self.slicer(name)).expect("a slicer");
        let item = |item: &ferroui_spreadsheet_core::slicer::SlicerItem| match item.is_selected {
            true => item.text.to_string(),
            false => format!("({})", item.text),
        };
        painted.items.iter().map(item).collect::<Vec<_>>().join(" ")
    }

    /// The middle of a button of a slicer in the window.
    fn button_of(&self, name: &str, item: usize) -> ferroui_base::Point {
        let (id, grid) = (self.slicer(name), self.control.grid());
        let place = grid.painted_slicer(id).unwrap().button(item).expect("a button that is seen").center();
        self.at_grid(grid.place_in_slicer(id, place).unwrap())
    }

    fn header_of(&self, name: &str, part: ferroui_spreadsheet_rendering::SlicerPart) -> ferroui_base::Point {
        let (id, grid) = (self.slicer(name), self.control.grid());
        let place = grid.painted_slicer(id).unwrap().header_button(part).expect("a button").center();
        self.at_grid(grid.place_in_slicer(id, place).unwrap())
    }

    fn hidden_rows(&self) -> Vec<u32> {
        let is_hidden = |row: &u32| self.session.read_sheet(|_, sheet| sheet.rows.get(*row).is_hidden) == Some(true);
        (0..10).filter(is_hidden).map(|row| row + 1).collect()
    }
}

#[test]
fn slicers_filter_a_table() {
    use ferroui_spreadsheet_rendering::SlicerPart;
    run(|| {
        let stage = stage(&SALES);
        stage.select("B2");
        assert!(!stage.execute(C::InsertSlicer));
        stage.execute(C::InsertTable);
        stage.accept();
        assert!(stage.execute(C::InsertSlicer));
        stage.press_named("Region");
        stage.press_named("Product");
        stage.accept();
        assert_eq!((stage.drawings(), stage.control.grid().selected_drawings()), (2, vec![stage.slicer("Product")]));
        assert_eq!(stage.items_of("Product"), "Coffee Juice Tea");
        stage.click_at(stage.button_of("Product", 2), NONE);
        assert_eq!((stage.items_of("Product"), stage.hidden_rows()), ("(Coffee) (Juice) Tea".to_owned(), vec![3, 5]));
        // With Control, with the button that takes several, and with Shift.
        stage.click_at(stage.button_of("Product", 0), CONTROL);
        assert_eq!((stage.items_of("Product"), stage.hidden_rows()), ("Coffee (Juice) Tea".to_owned(), vec![5]));
        stage.click_at(stage.header_of("Product", SlicerPart::Several), NONE);
        assert!(stage.control.status().unwrap().is_checked(C::SlicerMultiSelect));
        stage.click_at(stage.button_of("Product", 2), NONE);
        assert_eq!(stage.items_of("Product"), "Coffee (Juice) (Tea)");
        assert!(stage.execute(C::SlicerMultiSelect) && !stage.control.grid().slicer_adds(stage.slicer("Product")));
        stage.click_at(stage.button_of("Product", 0), NONE);
        stage.click_at(stage.button_of("Product", 1), SHIFT);
        assert_eq!(stage.items_of("Product"), "Coffee Juice (Tea)");
        // Each is a step of its own, and the other slicer knows what has no data.
        stage.session.undo();
        settle();
        assert_eq!(stage.items_of("Product"), "Coffee (Juice) (Tea)");
        let regions = stage.control.grid().painted_slicer(stage.slicer("Region")).unwrap();
        let with_data: Vec<String> =
            regions.items.iter().filter(|item| item.has_data).map(|item| item.text.to_string()).collect();
        assert_eq!(with_data, ["North"]);
        stage.click_at(stage.header_of("Product", SlicerPart::Clear), NONE);
        assert_eq!((stage.items_of("Product"), stage.hidden_rows()), ("Coffee Juice Tea".to_owned(), vec![]));
        assert!(!stage.execute(C::ClearSlicer));
        // Over several buttons.
        stage.drag_plain(stage.button_of("Product", 1), stage.button_of("Product", 2));
        assert_eq!(stage.items_of("Product"), "(Coffee) Juice Tea");
        stage.key(Key::C, ferroui_base::input::RawInputModifiers::ALT);
        assert_eq!(stage.items_of("Product"), "Coffee Juice Tea");
        // With the keys.
        stage.key(Key::Enter, NONE);
        stage.key(Key::Down, NONE);
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.items_of("Product"), "(Coffee) Juice (Tea)");
        stage.key(Key::Up, NONE);
        stage.key(Key::Space, CONTROL);
        assert_eq!(stage.items_of("Product"), "Coffee Juice (Tea)");
        stage.key(Key::Escape, NONE);
        assert_eq!(stage.control.grid().selected_drawings().len(), 1);
        stage.close();
    });
}

#[test]
fn slicers_have_settings_and_sizes() {
    use crate::editor::EditorNumber as N;
    run(|| {
        let stage = stage(&SALES);
        stage.select("B2");
        stage.execute(C::InsertTable);
        stage.accept();
        stage.execute(C::InsertSlicer);
        stage.press_named("Product");
        stage.accept();
        assert!(stage.execute(C::SlicerSettings));
        stage.type_in("Name", "Goods");
        stage.type_in("Caption", "What");
        stage.press_named("Descending (Z to A)");
        stage.accept();
        assert_eq!(stage.items_of("Goods"), "Tea Juice Coffee");
        let id = stage.slicer("Goods");
        let painted = || stage.control.grid().painted_slicer(id).unwrap();
        assert_eq!(&*painted().slicer.caption, "What");
        // Two columns, whose buttons have a size.
        let number = |number: N| stage.control.number(number, &stage.control.status().unwrap()).unwrap();
        assert!(stage.control.set_number(N::SlicerColumns, 2.0));
        assert!(stage.control.set_number(N::SlicerButtonHeight, 0.5));
        assert!(stage.control.set_number(N::SlicerButtonWidth, 1.5));
        settle();
        assert_eq!([N::SlicerColumns, N::SlicerButtonHeight].map(number), [2.0, 0.5]);
        assert!((number(N::SlicerButtonWidth) - 1.5).abs() < 0.03, "{}", number(N::SlicerButtonWidth));
        assert_eq!(painted().row_count, 2);
        // It is moved by its header, and stays where it is when that is not wanted.
        let (frame, top) = (stage.control.grid().bounds_of_drawing(id).unwrap(), 12.0);
        let start = stage.at_grid(ferroui_base::Point::new(frame.x + 20.0, frame.y + top));
        stage.drag_plain(start, ferroui_base::Point::new(start.x - 60.0, start.y));
        let moved = stage.control.grid().bounds_of_drawing(id).unwrap();
        assert!((frame.x - moved.x - 60.0).abs() < 2.0, "{frame:?} {moved:?}");
        stage.control.change_slicers("Lock Slicer", |slicer| slicer.is_position_locked = true);
        settle();
        let start = stage.at_grid(ferroui_base::Point::new(moved.x + 20.0, moved.y + top));
        stage.drag_plain(start, ferroui_base::Point::new(start.x - 60.0, start.y));
        assert_eq!(stage.control.grid().bounds_of_drawing(id).unwrap(), moved);
        // A copy has the same filter, and comes back after it was cut.
        stage.execute(C::Copy);
        stage.execute(C::Paste);
        assert_eq!(stage.drawings(), 2);
        stage.session.undo();
        settle();
        stage.control.grid().select_drawings(&[id]);
        stage.click_at(stage.button_of("Goods", 0), NONE);
        stage.execute(C::Cut);
        assert_eq!((stage.drawings(), stage.session.read_workbook(|workbook| workbook.slicer_caches.len())), (0, 0));
        stage.execute(C::Paste);
        assert_eq!((stage.drawings(), stage.items_of("Goods")), (1, "Tea (Juice) (Coffee)".to_owned()));
        assert!(!stage.control.status().unwrap().is_enabled(C::RotateRight));
        stage.close();
    });
}

#[test]
fn slicers_filter_pivot_tables() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        assert!(stage.execute(C::InsertSlicer));
        stage.press_named("Product");
        stage.accept();
        assert_eq!(stage.items_of("Product"), "Coffee Juice Tea");
        let shown = || stage.grid_of("A3:B7").into_iter().filter(|row| row != "|").collect::<Vec<_>>();
        let whole = shown();
        stage.click_at(stage.button_of("Product", 0), NONE);
        assert_eq!(shown(), ["Row Labels|Sum of Units", "North|3", "Grand Total|3"]);
        assert_eq!(stage.control.grid().selected_drawings().len(), 1);
        // Without a connection the table is whole again.
        assert!(stage.execute(C::SlicerConnections));
        assert_eq!(stage.title(), "Report Connections (Product)");
        stage.press_named("PivotTable1 (Sheet2)");
        stage.accept();
        assert_eq!(shown(), whole);
        stage.control.grid().select_drawings(&[]);
        stage.select("A4");
        assert!(stage.execute(C::PivotConnections));
        stage.press_named("Product");
        stage.accept();
        stage.click_at(stage.button_of("Product", 1), NONE);
        assert_eq!(shown(), ["Row Labels|Sum of Units", "South|1", "Grand Total|1"]);
        stage.close();
    });
}

#[test]
fn a_chart_gets_a_sheet_of_its_own() {
    run(|| {
        let stage = stage(&LIST);
        stage.select("A1:B3");
        stage.execute(C::InsertChartSheet);
        let kinds = |stage: &Stage<SpreadsheetEditor>| {
            stage.session.read_workbook(|book| book.sheets().map(|sheet| sheet.kind).collect::<Vec<_>>())
        };
        assert_eq!(kinds(&stage), [SheetKind::Chart, SheetKind::Worksheet]);
        let chart = stage.session.active_sheet();
        assert_eq!(stage.session.read_sheet(|_, sheet| sheet.name.to_string()).unwrap(), "Chart1");
        // The chart is always selected, and nothing is there for cells.
        let status = stage.control.status().unwrap();
        assert!(status.has_chart && !status.is_enabled(C::Paste) && !status.is_enabled(C::DeleteDrawings));
        assert!(status.is_enabled(C::ChartLegend) && status.contexts() == [EditorContext::Chart]);
        let (grid, before) = (stage.control.grid(), stage.session.workbook());
        grid.select_drawings(&[]);
        for key in [Key::Delete, Key::Home, Key::Right, Key::Right, Key::F2, Key::Escape, Key::Escape] {
            stage.key(key, NONE);
        }
        stage.text("7");
        assert_eq!((grid.selected_drawings().len(), grid.edit_mode()), (1, None));
        assert!(before.is_state_of(&stage.session.workbook()));
        // It is as large as the window until it gets a zoom.
        let size = || {
            let size = grid.bounds_of_drawing(grid.selected_drawings()[0]).unwrap().size();
            (size.width.round(), size.height.round())
        };
        let window = (grid.bounds().width, grid.bounds().height);
        assert_eq!(size(), window);
        stage.execute(C::ZoomTo100);
        assert_eq!((size().0, grid.zoom_percent()), (922.0, 100));
        stage.execute(C::ZoomToSelection);
        assert_eq!(size(), window);
        // Back to the worksheet, where the chart can be moved and deleted.
        stage.execute(C::MoveChart);
        assert_eq!(stage.title(), "Move Chart");
        stage.press_named("Object in a worksheet");
        stage.accept();
        assert_eq!((kinds(&stage), stage.control.status().unwrap().has_chart), (vec![SheetKind::Worksheet], true));
        assert!(stage.session.read_workbook(|book| book.sheet(chart).is_none()));
        stage.execute(C::MoveChart);
        stage.control.close_dialog();
        assert!(!stage.control.move_chart_to_new_sheet("Sheet1"));
        stage.control.close_dialog();
        assert!(stage.control.move_chart_to_new_sheet("Units"));
        assert_eq!(stage.session.read_sheet(|_, sheet| sheet.name.to_string()).unwrap(), "Units");
        stage.execute(C::Undo);
        assert_eq!((kinds(&stage).len(), stage.drawings()), (1, 1));
        stage.close();
    });
}

/// The selected chart as the worksheet shows it: the name and the values of each series.
fn shown_series(stage: &Stage<SpreadsheetEditor>) -> Vec<(String, Vec<f64>)> {
    settle();
    let chart = stage.control.grid().shown_chart().expect("no chart is selected");
    let values = |series: &ferroui_openxml_charts::model::Series| {
        series.values.values.iter().map(|value| value.unwrap_or(f64::NAN)).collect()
    };
    chart.painted.space.series().map(|(_, series)| (series.name().unwrap_or_default().to_string(), values(series))).collect()
}

/// The names of the buttons on the selected chart, and whether their fields are filtered.
fn field_buttons(stage: &Stage<SpreadsheetEditor>) -> Vec<(String, bool)> {
    settle();
    let chart = stage.control.grid().shown_chart().expect("no chart is selected");
    let drawn = &chart.painted.drawing.field_buttons;
    let buttons = drawn.iter().map(|(index, _)| &chart.painted.space.field_buttons[*index]);
    buttons.map(|button| (button.text.to_string(), button.is_filtered)).collect()
}

#[test]
fn charts_of_pivot_tables_follow_them() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        stage.select("A5");
        stage.execute(C::InsertPivotChart);
        assert_eq!(stage.drawings(), 1);
        let status = stage.control.status().unwrap();
        assert_eq!(status.contexts(), [EditorContext::PivotChart, EditorContext::Chart]);
        assert!(
            !status.is_enabled(C::SelectChartData) && status.is_enabled(C::RefreshPivot) && !status.is_enabled(C::DeletePivot)
        );
        assert_eq!(shown_series(&stage), [("Total".to_owned(), vec![2.0, 7.0, 6.0])]);
        assert_eq!(field_buttons(&stage), [("Sum of Units".to_owned(), false), ("Region".to_owned(), false)]);
        // The list of fields is for the chart while that is selected, and the chart shows each change.
        let list = stage.control.pivot_field_list().clone();
        assert!(list.is_visible());
        stage.check_field("Product");
        assert_eq!(shown_series(&stage)[0].1, [2.0, 3.0, 4.0, 1.0, 5.0]);
        stage.execute(C::Undo);
        assert_eq!(shown_series(&stage)[0].1, [2.0, 7.0, 6.0]);
        // Rows become series.
        stage.execute(C::SwitchRowsAndColumns);
        let names: Vec<String> = shown_series(&stage).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["East", "North", "South"]);
        stage.execute(C::SwitchRowsAndColumns);
        // The names of the worksheet and of the table are in the chart.
        let sheet = stage.session.active_sheet();
        stage.session.edit("Rename", None, |workbook| Ok(workbook.rename_sheet(sheet, "All Sales")?)).unwrap();
        assert_eq!(shown_series(&stage)[0].1, [2.0, 7.0, 6.0]);
        let source =
            |stage: &Stage<SpreadsheetEditor>| stage.control.grid().shown_chart().unwrap().painted.space.pivot_source.clone();
        assert!(source(&stage).unwrap().contains("All Sales"), "{:?}", source(&stage));
        // The buttons can be hidden.
        stage.execute(C::PivotFieldButtons);
        assert!(field_buttons(&stage).is_empty());
        assert!(stage.control.status().unwrap().chart_buttons == Some(false));
        stage.execute(C::PivotFieldButtons);
        // Saved and opened it is the same.
        let bytes = stage.session.to_bytes(FileFormat::default()).unwrap();
        stage.session.open_bytes(bytes, None).unwrap();
        settle();
        stage.control.grid().select_drawings(&[stage.session.read_sheet(|_, sheet| sheet.drawings[0].id).unwrap()]);
        assert_eq!(shown_series(&stage), [("Total".to_owned(), vec![2.0, 7.0, 6.0])]);
        assert_eq!(stage.control.status().unwrap().contexts()[0], EditorContext::PivotChart);
        // Without its table it keeps what it had. Going to another cell leaves the chart.
        stage.select("A4");
        stage.execute(C::DeletePivot);
        stage.control.grid().select_drawings(&[stage.session.read_sheet(|_, sheet| sheet.drawings[0].id).unwrap()]);
        assert_eq!(shown_series(&stage), [("Total".to_owned(), vec![2.0, 7.0, 6.0])]);
        assert_eq!(stage.control.status().unwrap().contexts(), [EditorContext::Chart]);
        stage.execute(C::Undo);
        stage.control.grid().select_drawings(&[stage.session.read_sheet(|_, sheet| sheet.drawings[0].id).unwrap()]);
        assert_eq!(stage.control.status().unwrap().contexts()[0], EditorContext::PivotChart);
        stage.close();
    });
}

#[test]
fn buttons_on_a_chart_filter_its_pivot_table() {
    run(|| {
        let stage = stage(&SALES);
        // The dialog makes the table and its chart.
        stage.select("B2");
        stage.execute(C::InsertPivotChart);
        assert_eq!(stage.title(), "Create PivotChart");
        stage.accept();
        assert_eq!(stage.drawings(), 1);
        for name in ["Region", "Units"] {
            stage.check_field(name);
        }
        settle();
        let chart = stage.control.grid().shown_chart().unwrap();
        let (_, area) = *chart.painted.drawing.field_buttons.last().unwrap();
        stage.click_at(stage.at_grid(chart.frame.to_grid(area.center())), NONE);
        settle();
        assert!(stage.control.is_filter_open(), "no menu is open");
        stage.control.check_filter_row(0, false);
        stage.control.accept_filter();
        assert_eq!(shown_series(&stage), [("Total".to_owned(), vec![7.0, 6.0])]);
        assert_eq!(field_buttons(&stage).last(), Some(&("Region".to_owned(), true)));
        stage.close();
    });
}

#[test]
fn only_some_kinds_of_charts_can_show_a_pivot_table() {
    run(|| {
        let stage = stage(&SALES);
        stage.make_pivot(&["Region", "Units"]);
        let scatter = ChartKind::ALL.iter().copied().find(|kind| kind.family() == ferroui_openxml_charts::ChartFamily::Scatter);
        assert!(!stage.control.insert_chart(scatter.unwrap()));
        assert!(stage.title().contains("Insert Chart") && stage.drawings() == 0);
        stage.control.close_dialog();
        assert!(stage.control.insert_chart(ChartKind::ALL[0]));
        assert!(stage.control.status().unwrap().chart_buttons.is_some());
        stage.close();
    });
}

#[test]
fn a_form_control_is_put_on_the_cells_and_formatted() {
    run(|| {
        let stage = stage(&[("A1", "North"), ("A2", "South"), ("A3", "East")]);
        assert!(!stage.control.status().unwrap().is_enabled(C::FormatControl));
        assert!(stage.control.draw_control(ControlKind::DropDown));
        stage.click_at(stage.at_grid(Point::new(300.0, 120.0)), NONE);
        assert_eq!(stage.drawings(), 1);
        let status = stage.control.status().unwrap();
        assert!(status.has_control && !status.has_shape && !status.is_enabled(C::RotateRight));
        // The keys for the format of cells are for what is selected.
        stage.execute(C::FormatCells);
        assert_eq!(stage.title(), "Format Control");
        stage.type_in("Input range", "$A$1:$A$3");
        stage.type_in("Cell link", "C1");
        stage.accept();
        assert!(!stage.control.has_dialog());
        let control = || stage.control.grid().selected_controls()[0].1.clone();
        let shown = |formula: &Option<std::sync::Arc<Expression>>| formula.as_ref().map(|formula| formula.to_string());
        assert_eq!((shown(&control().source), shown(&control().link)), (Some("$A$1:$A$3".into()), Some("$C$1".into())));
        let id = stage.control.grid().selected_drawings()[0];
        assert!(stage.control.grid().set_value_of_control(id, "East"));
        assert_eq!(stage.shown("C1"), "3");

        // A copy has a name of its own, and both stay.
        stage.execute(C::Copy);
        stage.execute(C::Paste);
        assert_eq!(stage.drawings(), 2);
        stage.execute(C::DeleteDrawings);
        assert_eq!(stage.drawings(), 1);
        stage.close();
    });
}
