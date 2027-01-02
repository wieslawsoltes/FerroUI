//! Tests of the whole editor with the pointer and the keys of a window.

use super::SpreadsheetEditor;
use crate::commands::EditorCommand as C;
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, CONTROL, NONE, SHIFT};
use ferroui_base::input::Key;
use ferroui_base::{ObjectType, Ref, Upcast, Visual};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Button, ComboBox, Control, DockPanel, TextBlock, TextBox};
use ferroui_openxml_charts::ChartKind;
use ferroui_spreadsheet_core::conditional::ConditionKind;
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::{CellValue, Workbook};
use ferroui_spreadsheet_xlsx::{FileFormat, Source};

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

    fn accept(&self) {
        self.control.accept_dialog();
        settle();
    }

    fn title(&self) -> String {
        self.control.dialog_title().unwrap_or_default()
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
        for kind in ChartKind::ALL {
            stage.control.change_chart("Kind", |editor| {
                editor.set_kind(*kind);
            });
            settle();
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
        stage.control.grid().select_drawings(&ids[..1]);
        stage.execute(C::EditDrawingText);
        if stage.control.has_dialog() {
            stage.accept();
        }
        stage.close();
    });
}

/// Every command, and every dialog accepted as it opens, on several kinds of workbooks.
#[test]
fn every_command_runs_anywhere() {
    run(|| {
        type Prepare = fn(&Stage<SpreadsheetEditor>);
        let states: [(&[(&str, &str)], Prepare); 6] = [
            (&[], |_| {}),
            (&LIST, |stage| stage.select("A1:C4")),
            (&LIST, |stage| {
                stage.select("B3");
                stage.execute(C::InsertTable);
                stage.accept();
            }),
            (&LIST, |stage| stage.select("A2,B3:C4,E1:E1048576")),
            (&LIST, |stage| {
                stage.select("A1:B4");
                stage.control.insert_chart(ChartKind::ALL[0]);
            }),
            (&LIST, |stage| {
                stage.select("XFC1048570:XFD1048576");
                stage.text("x");
                stage.key(Key::Enter, CONTROL);
            }),
        ];
        // What opens a window of the system, or waits for one.
        let left_out = [C::Open, C::Save, C::SaveAs, C::InsertPicture, C::Print, C::ExportPdf, C::OpenLink];
        for (cells, prepare) in states {
            for command in C::ALL.iter().copied().filter(|command| !left_out.contains(command)) {
                let stage = stage(cells);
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
                let written = stage.session.to_bytes(FileFormat::default());
                let written = written.unwrap_or_else(|error| panic!("{}: {error}", command.name()));
                ferroui_spreadsheet_xlsx::read(written).unwrap_or_else(|error| panic!("{}: {error}", command.name()));
                while stage.session.undo() {}
                settle();
                stage.close();
            }
        }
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
