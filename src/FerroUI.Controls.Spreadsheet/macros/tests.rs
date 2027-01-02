//! Macros that run in the editor, with what the user does and sees.

use super::{MacroOptions, SpreadsheetMacros};
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, CONTROL, NONE, SHIFT};
use crate::{EditorCommand as C, SpreadsheetEditor, SpreadsheetSession};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{ObjectType, Point, Ref, Visual};
use ferroui_controls::{Button, TextBlock, TextBox};
use ferroui_controls_visualbasic::{FormControl, FormList, MacroSecurity};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_spreadsheet_xlsx::FileFormat;
use ferroui_visualbasic_forms::office;
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_project::{Designer, DesignerNode, ModuleKind, ProjectModule};
use std::rc::Rc;

/// An editor whose workbook has macros.
struct Macro {
    stage: Stage<SpreadsheetEditor>,
    home: Rc<SpreadsheetMacros>,
}

fn all_of<T: ObjectType>(root: &Visual) -> Vec<Ref<T>> {
    root.get_visual_descendants().filter_map(|visual| visual.cast::<T>()).collect()
}

fn stage(cells: &[(&str, &str)], options: MacroOptions) -> Macro {
    let (session, control) = (session_with(cells), SpreadsheetEditor::new());
    control.set_session(Some(&session));
    let home = control.enable_macros(options);
    let window = window_with(control.clone(), 1000.0, 700.0);
    control.focus_cells();
    settle();
    Macro { stage: Stage { window, control, session }, home }
}

/// Gives a workbook its modules. Those of worksheets have the names that they have without a file.
fn write_macros(home: &SpreadsheetMacros, session: &Rc<SpreadsheetSession>, modules: &[(&str, &str)]) -> Rc<Macros> {
    let book = home.book_of(session).expect("the workbook is open");
    let as_book: Rc<dyn ferroui_spreadsheet_automation::Book> = book.clone();
    home.excel().follow_sheets(&as_book, true);
    book.macros.change_project(|project| {
        for (name, code) in modules {
            match project.module_mut(name) {
                Some(module) => module.code = (*code).into(),
                None => project.modules.push(ProjectModule::standard(name, code)),
            }
        }
    });
    book.macros.set_enabled(true);
    settle();
    book.macros.clone()
}

/// An editor with cells and macros that may run.
fn with_macros(cells: &[(&str, &str)], modules: &[(&str, &str)]) -> Macro {
    let made = stage(cells, MacroOptions::default());
    write_macros(&made.home, &made.stage.session, modules);
    made
}

impl Macro {
    fn run(&self, name: &str) {
        assert!(self.home.run(name), "{name} does not run: {:?}", self.texts());
        settle();
    }

    fn shown(&self, at: &str) -> String {
        let session = self.session();
        session.read_workbook(|workbook| workbook.shown_text(session.active_sheet(), cell(at)))
    }

    /// The workbook that is shown.
    fn session(&self) -> Rc<SpreadsheetSession> {
        self.stage.control.session().unwrap()
    }

    fn texts(&self) -> Vec<String> {
        all_of::<TextBlock>(self.home.desk()).iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }

    fn says(&self, text: &str) -> bool {
        self.texts().iter().any(|own| own == text)
    }

    fn press(&self, name: &str) {
        self.press_in(self.home.desk(), name);
    }

    fn press_in(&self, root: &Visual, name: &str) {
        let has_name = |button: &Ref<Button>| {
            button.content().and_then(|content| content.downcast_ref::<String>().cloned()).as_deref() == Some(name)
        };
        let button = all_of::<Button>(root).into_iter().rev().find(has_name);
        let button = button.unwrap_or_else(|| panic!("no button {name} in {:?}", self.texts()));
        assert!(button.is_enabled(), "{name} cannot be pressed");
        button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
        settle();
    }

    fn close(self) {
        self.stage.close();
    }
}

#[test]
fn a_macro_is_one_step_and_asks() {
    run(|| {
        let code = "Sub Fill()\n\
            Dim Answer\n\
            Range(\"A1\").Value = 5\n\
            Range(\"B1:B3\").Formula = \"=$A$1*ROW()\"\n\
            Answer = MsgBox(\"Go on?\", vbYesNo)\n\
            If Answer = vbYes Then Range(\"C1\").Value = InputBox(\"A name\")\n\
            Range(\"C2\").Select\n\
            End Sub\n";
        let made = with_macros(&[("A1", "1")], &[("Module1", code)]);
        made.run("Fill");
        assert!(made.says("Go on?"), "{:?}", made.texts());
        // What was written until the question is shown behind it.
        assert_eq!(made.shown("B3"), "15");
        assert!(!made.stage.control.status().unwrap().is_enabled(C::ShowMacros));
        made.press("Yes");
        assert!(made.says("A name"));
        let input = all_of::<TextBox>(made.home.desk()).pop().unwrap();
        input.set_text(Some("Ann"));
        settle();
        made.press("OK");
        assert_eq!((made.shown("A1"), made.shown("C1")), ("5".to_owned(), "Ann".to_owned()));
        assert_eq!(made.session().active_cell(), cell("C2"));
        assert_eq!(made.session().read(|document| document.undo_names().next().map(str::to_owned)).as_deref(), Some("Fill"));
        made.stage.control.execute(C::Undo);
        settle();
        assert_eq!((made.shown("A1"), made.shown("B3"), made.shown("C1")), ("1".to_owned(), String::new(), String::new()));
        made.stage.control.execute(C::Redo);
        settle();
        assert_eq!(made.shown("B3"), "15");
        made.close();
    });
}

#[test]
fn macros_answer_what_the_user_does() {
    run(|| {
        let sheet = "Private Sub Worksheet_Change(ByVal Target As Range)\n\
            If Target.Column > 3 Then Exit Sub\n\
            Application.EnableEvents = False\n\
            Range(\"E1\").Value = Target.Address(False, False)\n\
            Application.EnableEvents = True\n\
            End Sub\n\
            Private Sub Worksheet_SelectionChange(ByVal Target As Range)\n\
            Range(\"E2\").Value = Target.Address(False, False)\n\
            End Sub\n\
            Private Sub Worksheet_BeforeDoubleClick(ByVal Target As Range, Cancel As Boolean)\n\
            Range(\"E3\").Value = Target.Address(False, False)\n\
            Cancel = Target.Row = 1\n\
            End Sub\n";
        let book = "Private Sub Workbook_NewSheet(ByVal Sh As Object)\n\
            Sheets(1).Range(\"E4\").Value = Sh.Name\n\
            End Sub\n\
            Private Sub Workbook_SheetActivate(ByVal Sh As Object)\n\
            Sheets(1).Range(\"E5\").Value = Sheets(1).Range(\"E5\").Value & Sh.Name & \";\"\n\
            End Sub\n";
        let made = with_macros(&[("A1", "1"), ("B2", "=A1")], &[("Sheet1", sheet), ("ThisWorkbook", book)]);
        made.stage.text("7");
        made.stage.key(Key::Enter, NONE);
        assert_eq!((made.shown("A1"), made.shown("E1"), made.shown("E2")), ("7".into(), "A1".into(), "A2".into()));
        made.session().select(&[range("B1:C4")], cell("B1"));
        settle();
        assert_eq!(made.shown("E2"), "B1:C4");
        made.stage.key(Key::Delete, NONE);
        assert_eq!(made.shown("E1"), "B2");
        // The first row is not edited by a double click.
        let grid = made.stage.control.grid();
        for (at, is_edited) in [("B1", false), ("C3", true)] {
            let place = grid.place_of(range(at)).unwrap().center();
            let place = grid.translate_point(place, &made.stage.window).unwrap();
            made.stage.click_at(place, NONE);
            made.stage.click_at(place, NONE);
            assert_eq!((made.shown("E3").as_str(), grid.edit_mode().is_some()), (at, is_edited));
        }
        made.stage.key(Key::Escape, NONE);
        made.stage.control.execute(C::InsertSheet);
        settle();
        let first = made.session().read_workbook(|workbook| workbook.sheets().next().unwrap().id);
        made.session().activate(first);
        settle();
        assert_eq!((made.shown("E4"), made.shown("E5")), ("Sheet2".into(), "Sheet2;Sheet1;".into()));
        made.close();
    });
}

#[test]
fn a_file_waits_until_its_macros_are_enabled() {
    run(|| {
        let code = "Public Function Twice(X)\nTwice = X * 2\nEnd Function\n\
            Sub Auto_Open()\nRange(\"A3\").Value = \"auto\"\nEnd Sub\n\
            Private Sub Marker()\nEnd Sub\n";
        let open = "Private Sub Workbook_Open()\nRange(\"A2\").Value = \"open\"\nEnd Sub\n";
        let made = with_macros(&[("A1", "=Twice(21)")], &[("Module1", code), ("ThisWorkbook", open)]);
        made.home.excel();
        let book = made.home.book_of(&made.stage.session).unwrap();
        book.register_functions(&made.home);
        assert_eq!(made.shown("A1"), "42");
        let data = made.stage.session.to_bytes(FileFormat::MacroWorkbook).unwrap();
        made.close();

        let made = stage(&[], MacroOptions::default());
        made.session().open_bytes(data.clone(), Some("/data/Test.xlsm".as_ref())).unwrap();
        settle();
        assert!(made.home.is_blocked() && made.home.bar().is_shown());
        made.home.book_of(&made.session()).unwrap().note_unsaved();
        assert!(!made.session().read(|document| document.is_modified()));
        assert!(made.stage.control.status().unwrap().is_enabled(C::EnableMacros));
        assert_eq!((made.shown("A2"), made.shown("A3")), (String::new(), String::new()));
        assert!(!made.home.run("Auto_Open"));
        settle();
        made.press("OK");
        made.press_in(&made.stage.control, "Enable Content");
        assert!(!made.home.is_blocked() && !made.home.bar().is_shown());
        assert_eq!((made.shown("A1"), made.shown("A2"), made.shown("A3")), ("42".into(), "open".into(), "auto".into()));
        // The macros are in the file as they were.
        let again = made.session().to_bytes(FileFormat::MacroWorkbook).unwrap();
        let macros = |data: &[u8]| ferroui_spreadsheet_xlsx::read(data).unwrap().1.macros().unwrap();
        assert_eq!(macros(&data), macros(&again));
        made.close();

        for (security, is_run) in [(MacroSecurity::Disabled, false), (MacroSecurity::Enabled, true)] {
            let made = stage(&[], MacroOptions { security, ..MacroOptions::default() });
            made.session().open_bytes(data.clone(), None).unwrap();
            settle();
            assert!(!made.home.bar().is_shown());
            assert_eq!((made.home.is_blocked(), made.shown("A3") == "auto"), (!is_run, is_run));
            made.close();
        }
    });
}

#[test]
fn buttons_keys_and_the_list_run_macros() {
    run(|| {
        let code =
            "Sub Press()\nRange(\"D1\").Value = Range(\"D1\").Value + 1\nRange(\"D2\").Value = Application.Caller\nEnd Sub\n\
            Sub Keys()\nRange(\"D3\").Value = Range(\"D3\").Value + 1\nEnd Sub\n\
            Sub SetKeys()\nApplication.OnKey \"{F7}\", \"Keys\"\nApplication.OnKey \"{DELETE}\", \"\"\nEnd Sub\n";
        let made = with_macros(&[("A1", "1")], &[("Module1", code)]);
        let control = &made.stage.control;
        control.insert_shape("rect");
        settle();
        let id = control.grid().selected_drawings()[0];
        assert!(control.execute(C::AssignMacro));
        settle();
        assert!(made.says("Assign Macro"), "{:?}", made.texts());
        all_of::<TextBox>(made.home.desk())[0].set_text(Some("Press"));
        settle();
        made.press("OK");
        control.grid().select_drawings(&[]);
        settle();
        let place = made.session().read_sheet(|_, sheet| sheet.drawings[0].name.to_string()).unwrap();
        let center = control.grid().bounds_of_drawing(id).unwrap().center();
        let center = control.grid().translate_point(center, &made.stage.window).unwrap();
        made.stage.click_at(center, NONE);
        assert_eq!((made.shown("D1"), made.shown("D2")), ("1".to_owned(), place), "drawing {id}");
        assert!(control.grid().selected_drawings().is_empty());
        made.stage.click_at(center, CONTROL);
        assert_eq!(control.grid().selected_drawings(), [id]);
        assert_eq!(made.shown("D1"), "1");
        control.grid().select_drawings(&[]);

        made.run("SetKeys");
        control.focus_cells();
        made.stage.key(Key::F7, NONE);
        assert_eq!(made.shown("D3"), "1");
        made.session().select(&[range("A1")], cell("A1"));
        made.stage.key(Key::Delete, NONE);
        assert_eq!(made.shown("A1"), "1");
        // A macro can have a letter with Ctrl.
        made.home.macros_of(&made.session()).unwrap().change_project(|project| {
            project.module_mut("Module1").unwrap().set_macro_options("Keys", "Counts", Some('K'));
        });
        made.stage.key(Key::K, CONTROL | SHIFT);
        assert_eq!(made.shown("D3"), "2");

        control.execute(C::ShowMacros);
        settle();
        assert!(made.says("Macro"), "{:?}", made.texts());
        all_of::<TextBox>(made.home.desk())[0].set_text(Some("Keys"));
        settle();
        made.press("Run");
        assert_eq!(made.shown("D3"), "3");
        made.close();
    });
}

#[test]
fn macros_open_and_close_workbooks() {
    run(|| {
        let code = "Sub More()\n\
            Dim Made As Workbook\n\
            Set Made = Workbooks.Add\n\
            Made.Sheets(1).Range(\"A1\").Value = ThisWorkbook.Sheets(1).Range(\"A1\").Value * 2\n\
            Application.StatusBar = \"Two workbooks\"\n\
            End Sub\n\
            Sub Less()\n\
            Workbooks(Workbooks.Count).Close False\n\
            Application.StatusBar = False\n\
            End Sub\n";
        let made = with_macros(&[("A1", "21")], &[("Module1", code)]);
        made.run("More");
        assert_eq!(made.home.open_sessions().len(), 2);
        assert_eq!((made.shown("A1"), made.session().title()), ("42".to_owned(), "Book2".to_owned()));
        assert_eq!(made.home.appearance().status.as_deref(), Some("Two workbooks"));
        made.run("Book1!Less");
        assert_eq!((made.home.open_sessions().len(), made.shown("A1")), (1, "21".to_owned()));
        assert_eq!(made.home.appearance().status, None);
        // A new workbook is beside the one with something in it, and an empty one makes way.
        made.stage.control.execute(C::NewWorkbook);
        settle();
        made.stage.control.execute(C::NewWorkbook);
        settle();
        let names = |made: &Macro| made.home.open_sessions().iter().map(|own| own.title()).collect::<Vec<_>>();
        assert_eq!((names(&made), made.session().title()), (vec!["Book1".to_owned(), "Book2".to_owned()], "Book2".to_owned()));
        made.stage.control.execute(C::CloseWorkbook);
        settle();
        assert_eq!(names(&made), ["Book1"]);
        // The last workbook makes way for a new one.
        let last = made.session();
        made.home.close(&last);
        settle();
        assert_eq!((made.home.open_sessions().len(), made.shown("A1")), (1, String::new()));
        made.close();
    });
}

#[test]
fn a_macro_is_against_closing() {
    run(|| {
        let code = "Private Sub Workbook_BeforeClose(Cancel As Boolean)\n\
            Cancel = MsgBox(\"Really?\", vbYesNo) = vbNo\n\
            End Sub\n";
        let made = with_macros(&[], &[("ThisWorkbook", code)]);
        let left = Rc::new(std::cell::Cell::new(0));
        for (button, count) in [("No", 0), ("Yes", 1)] {
            let left = left.clone();
            let seen = left.clone();
            made.home.leave_all(move || left.set(left.get() + 1));
            settle();
            assert!(made.says("Really?"));
            made.press(button);
            if count == 1 {
                // The cells were changed, too.
                made.press_in(&made.stage.control, "Don't Save");
            }
            assert_eq!(seen.get(), count, "{button}");
        }
        made.close();
    });
}

/// The code of the first standard module of a workbook.
fn code_of(macros: &Macros) -> String {
    let project = macros.project();
    let modules = project.as_ref().map(|project| project.modules.clone()).unwrap_or_default();
    modules.into_iter().find(|module| module.name == "Module1").map(|module| module.code.to_string()).unwrap_or_default()
}

/// The lines of a macro without its comments.
fn lines_of(code: &str) -> Vec<String> {
    let lines = code.lines().map(str::trim).filter(|line| !line.starts_with('\'') && !line.is_empty());
    lines.filter(|line| !line.starts_with("Sub ") && *line != "End Sub").map(str::to_owned).collect()
}

#[test]
fn what_the_user_does_is_recorded() {
    run(|| {
        let cells = [("A1", "pear"), ("A2", "apple"), ("A3", "fig")];
        let made = stage(&cells, MacroOptions::default());
        let status = || made.stage.control.status().unwrap();
        assert!(status().is_enabled(C::RecordMacro) && !status().is_enabled(C::StopRecording));
        assert!(made.stage.control.execute(C::RecordMacro));
        settle();
        // The name of a cell is none for a macro.
        let name = all_of::<TextBox>(made.home.desk()).swap_remove(0);
        assert_eq!(name.text().unwrap_or_default().to_string(), "Macro1");
        name.set_text(Some("AB12"));
        made.press("OK");
        assert!(made.texts().iter().any(|text| text.contains("must not look like")), "{:?}", made.texts());
        made.press("OK");
        name.set_text(Some("Fruit"));
        all_of::<TextBox>(made.home.desk())[1].set_text(Some("q"));
        made.press("OK");
        assert!(made.home.is_recording() && made.home.desk().windows().is_empty());
        made.stage.control.focus_cells();
        settle();
        assert!(status().is_enabled(C::StopRecording));

        // Typing, a format, a sort, a copy and a look at an edit that is not done.
        made.stage.session.select(&[range("B1")], cell("B1"));
        made.stage.text("7");
        made.stage.key(Key::Enter, NONE);
        made.stage.text("=B1*2");
        made.stage.key(Key::Enter, NONE);
        made.stage.session.select(&[range("A1:A3")], cell("A1"));
        made.stage.key(Key::B, CONTROL);
        made.stage.session.preview(Some(&|workbook| {
            workbook.clear(workbook.active_sheet, &[range("A1:A3")], ferroui_spreadsheet_core::edit::Clear::CONTENTS)
        }));
        settle();
        made.stage.session.preview(None);
        made.stage.control.execute(C::SortAscending);
        settle();
        made.stage.key(Key::C, CONTROL);
        made.stage.session.select(&[range("D1")], cell("D1"));
        made.stage.control.execute(C::PasteValues);
        settle();
        made.stage.key(Key::Escape, NONE);
        // What is taken back is not in the macro.
        made.stage.session.select(&[range("F1")], cell("F1"));
        made.stage.text("oops");
        made.stage.key(Key::Enter, NONE);
        made.stage.control.execute(C::Undo);
        settle();
        let shown = |at: &str| made.shown(at);
        let after = ["A1", "A2", "A3", "B1", "B2", "D1", "D3", "F1"].map(shown);
        assert_eq!(after, ["apple", "fig", "pear", "7", "14", "apple", "pear", ""]);
        assert!(made.stage.control.execute(C::StopRecording));
        settle();
        assert!(!made.home.is_recording() && made.stage.session.read(|document| document.is_modified()));

        let macros = made.home.macros_of(&made.stage.session).unwrap();
        let code = code_of(&macros);
        println!("{code}");
        assert_eq!(
            macros.list().iter().map(|own| (own.name.to_string(), own.key)).collect::<Vec<_>>(),
            [("Fruit".into(), Some('q'))]
        );
        let lines = lines_of(&code);
        for wanted in [
            "Range(\"B1\").Select",
            "ActiveCell.FormulaR1C1 = \"7\"",
            "ActiveCell.FormulaR1C1 = \"=R[-1]C*2\"",
            "Selection.Font.Bold = True",
            "Selection.Copy",
            "Application.CutCopyMode = False",
        ] {
            assert!(lines.iter().any(|line| line == wanted), "{wanted} is not in {lines:#?}");
        }
        assert!(!code.contains("oops") && !code.contains("ClearContents"));
        assert!(lines.iter().any(|line| line.contains("xlPasteValues")), "{lines:#?}");

        // The macro does the same with the cells as they were.
        let next = made.home.add_workbook().unwrap();
        settle();
        next.edit("Typing", None, |workbook| {
            for (at, text) in cells {
                let entry = ferroui_spreadsheet_core::edit::Entry { text, now: 0.0 };
                workbook.enter(workbook.active_sheet, &[range(at)], cell(at), entry)?;
            }
            Ok(())
        });
        settle();
        assert!(made.home.run("Book1!Fruit"), "{:?}", made.texts());
        settle();
        assert!(made.texts().is_empty(), "{:?}", made.texts());
        assert_eq!(["A1", "A2", "A3", "B1", "B2", "D1", "D3", "F1"].map(|at| made.shown(at)), after);
        made.close();
    });
}

#[test]
fn workbooks_and_macros_are_recorded() {
    run(|| {
        let made = with_macros(&[("A1", "1")], &[("Module1", "Sub Twice()\nActiveCell.Value = ActiveCell.Value * 2\nEnd Sub\n")]);
        let record = |name: &str, is_new: bool| {
            let description = crate::MacroDescription { name: name.into(), ..Default::default() };
            assert!(made.home.start_recording(description, is_new));
        };
        record("Steps", false);
        made.home.set_relative_references(true);
        made.run("Twice");
        made.stage.session.select(&[range("B3")], cell("B3"));
        settle();
        made.home.set_relative_references(false);
        let first = made.session();
        made.home.add_workbook().unwrap();
        settle();
        made.home.show(&first);
        settle();
        assert_eq!(made.home.stop_recording().as_deref(), Some("Steps"));
        let macros = made.home.macros_of(&first).unwrap();
        assert_eq!(macros.list().len(), 2);
        let lines = lines_of(&code_of(&macros));
        assert_eq!(
            lines[1..],
            [
                "Application.Run \"Book1!Twice\"",
                "ActiveCell.Offset(2, 1).Range(\"A1\").Select",
                "Workbooks.Add",
                "Windows(\"Book1\").Activate",
            ]
        );
        // One that is stored in a new workbook leaves this one as it is.
        let count = made.home.open_sessions().len();
        record("Other", true);
        assert_eq!(made.home.stop_recording().as_deref(), Some("Other"));
        let sessions = made.home.open_sessions();
        assert_eq!((sessions.len(), macros.list().len()), (count + 1, 2));
        assert_eq!(made.home.macros_of(&sessions[count]).unwrap().list()[0].name.to_string(), "Other");
        made.close();
    });
}

#[cfg(feature = "visual-basic-editor")]
mod visual_basic {
    use super::*;
    use ferroui_controls::{TopLevel, Window};
    use ferroui_controls_visualbasic::{VisualBasicCommand as V, VisualBasicEditor};
    use ferroui_platform_integration::headless::HeadlessWindowExtensions;
    use ferroui_spreadsheet_core::Visibility;

    fn window_of(editor: &Rc<VisualBasicEditor>) -> Ref<Window> {
        TopLevel::get_top_level(Some(&editor.control())).and_then(|top| top.cast::<Window>()).expect("the editor has a window")
    }

    fn write(editor: &Rc<VisualBasicEditor>, text: &str) {
        for character in text.chars() {
            window_of(editor).key_text_input(&character.to_string());
            settle();
        }
    }

    fn texts_of(editor: &Rc<VisualBasicEditor>) -> Vec<String> {
        let of = |text: &Ref<TextBlock>| text.text().map(|text| text.to_string());
        all_of::<TextBlock>(&editor.control()).iter().filter_map(of).filter(|text| !text.is_empty()).collect()
    }

    #[test]
    fn macros_are_written_in_the_editor() {
        run(|| {
            let made = stage(&[("A1", "4")], MacroOptions::default());
            let session = made.session();
            session.saved_to(None);
            assert!(made.home.place_for_editor().made().is_none());
            assert!(made.stage.control.execute(C::ViewCode));
            settle();
            let editor = made.home.visual_basic();
            assert!(editor.is_shown());
            let texts = texts_of(&editor);
            for text in ["VBAProject (Book1)", "Sheet1", "ThisWorkbook"] {
                assert!(texts.iter().any(|own| own == text), "{text}: {texts:?}");
            }
            // To look at the code is no change of the workbook.
            assert!(!session.read(|document| document.is_modified()));
            editor.execute(V::InsertModule);
            settle();
            write(&editor, "Sub Twice()");
            window_of(&editor).key_press(Key::Enter, NONE, ferroui_base::input::PhysicalKey::None, None);
            settle();
            write(&editor, "Range(\"A1\") = Range(\"A1\") * 2");
            editor.execute(V::Run);
            settle();
            assert_eq!(made.shown("A1"), "8", "{:?}", texts_of(&editor));
            let macros = made.home.macros_of(&session).unwrap();
            assert_eq!(macros.list().len(), 1);
            assert!(session.read(|document| document.is_modified()));

            // Names and properties of worksheets.
            session.try_edit("Rename Sheet", None, |workbook| Ok(workbook.rename_sheet(workbook.active_sheet, "Data")?)).unwrap();
            settle();
            assert!(texts_of(&editor).iter().any(|own| own == "Sheet1 (Data)"), "{:?}", texts_of(&editor));
            let host = editor.host().clone();
            let of_sheet = |name: &str| {
                let list = host.properties_of(&macros, "Sheet1");
                list.into_iter().find(|own| own.name == name).map(|own| own.value).unwrap_or_default()
            };
            assert_eq!((of_sheet("Name"), of_sheet("Visible")), ("Data".to_owned(), "-1 - xlSheetVisible".to_owned()));
            host.set_property(&macros, "Sheet1", "Name", "Sales").unwrap();
            assert!(host.set_property(&macros, "Sheet1", "Name", "a/b").is_err());
            // The last worksheet that is visible stays so.
            assert!(host.set_property(&macros, "Sheet1", "Visible", "0 - xlSheetHidden").is_err());
            assert_eq!(
                session.read_sheet(|_, sheet| (sheet.name.to_string(), sheet.visibility)),
                Some(("Sales".into(), Visibility::Visible))
            );
            // A worksheet keeps its module when that gets another name.
            macros.change_project(|project| project.module_mut("Sheet1").unwrap().name = "SalesSheet".into());
            host.module_renamed(&macros, "Sheet1", "SalesSheet");
            settle();
            assert_eq!(
                session.read_sheet(|_, sheet| sheet.code_name.as_deref().map(str::to_owned)).flatten().as_deref(),
                Some("SalesSheet")
            );
            assert!(texts_of(&editor).iter().any(|own| own == "SalesSheet (Sales)"), "{:?}", texts_of(&editor));
            made.close();
        });
    }

    #[test]
    fn errors_open_the_editor() {
        run(|| {
            let code = "Sub Fails()\nDebug.Print \"before\"\nRange(\"A1\") = 1 / 0\nEnd Sub\n";
            let made = with_macros(&[("A1", "4")], &[("Module1", code)]);
            made.run("Fails");
            assert!(made.home.place_for_editor().made().is_none());
            made.press("Debug");
            let editor = made.home.visual_basic();
            assert!(editor.is_shown() && made.home.runner().is_standing());
            assert!(!editor.is_enabled(V::InsertModule));
            editor.execute(V::Reset);
            settle();
            assert!(!made.home.runner().is_running());

            // The button of the list shows the code of a macro.
            editor.hide();
            settle();
            made.home.show_list();
            settle();
            made.press("Edit");
            assert!(editor.is_shown() && editor.is_enabled(V::InsertModule));
            made.close();
        });
    }
}

#[test]
fn a_form_is_bound_to_cells() {
    run(|| {
        let form = "Begin MSForms.UserForm Order\n Caption = \"Order\"\n Width = 240\n Height = 160\n\
            Begin MSForms.ListBox Names\n RowSource = \"Sheet1!A2:B4\"\n ControlSource = \"D1\"\n ColumnCount = 2\n ColumnHeads = True\n\
            Left = 6\n Top = 6\n Width = 120\n Height = 72\n TabIndex = 0\nEnd\n\
            Begin MSForms.TextBox Share\n ControlSource = \"D2\"\n Left = 6\n Top = 84\n Width = 120\n Height = 18\n TabIndex = 1\nEnd\n\
            Begin MSForms.CommandButton Ok\n Caption = \"OK\"\n Left = 132\n Top = 6\n Width = 60\n Height = 20\n TabIndex = 2\nEnd\nEnd\n";
        let code = "Private Sub Ok_Click()\nRange(\"B4\") = Range(\"B4\") + 1: Range(\"D2\") = 0.5: Debug.Assert Share = \"\"\nEnd Sub\n";
        let made = with_macros(
            &[
                ("A1", "Name"),
                ("B1", "Count"),
                ("A2", "Bolt"),
                ("B2", "3"),
                ("A3", "Nail"),
                ("B3", "7"),
                ("A4", "Nut"),
                ("B4", "9"),
            ],
            &[("Module1", "Sub Main()\nOrder.Show vbModeless\nEnd Sub\n")],
        );
        let root = DesignerNode::parse(form).0.unwrap();
        let mut own = ProjectModule::new("Order", ModuleKind::Form, code);
        own.designer = Some(office::save(&Designer { root, ..Designer::default() }).unwrap());
        let macros = made.home.macros_of(&made.session()).unwrap();
        macros.change_project(|project| project.modules.push(own));
        made.run("Main");
        let form = made.home.runner().shown_forms().pop().unwrap();
        let item = |name: &str| form.find(name).unwrap();
        let names = item("Names");
        assert_eq!((names.rows().len(), names.rows().head(1), names.rows().text(2, 1)), (3, "Count", "9".to_owned()));

        // The user chooses a row, and the cell gets it at once.
        let list = all_of::<FormList>(made.home.desk()).pop().unwrap();
        let place = list.translate_point(Point::new(20.0, 30.0), &made.stage.window).unwrap();
        made.stage.window.mouse_down(place, MouseButton::Left, RawInputModifiers::NONE);
        made.stage.window.mouse_up(place, MouseButton::Left, RawInputModifiers::NONE);
        for key in [Key::Home, Key::Down] {
            made.stage.window.key_press(key, RawInputModifiers::NONE, PhysicalKey::None, None);
        }
        settle();
        assert_eq!((names.rows().current(), made.shown("D1")), (Some(1), "Nail".to_owned()));

        // What a procedure writes into the cells is seen in the form.
        let all = all_of::<FormControl>(made.home.desk());
        let place = all.last().unwrap().translate_point(Point::new(20.0, 10.0), &made.stage.window).unwrap();
        made.stage.window.mouse_down(place, MouseButton::Left, RawInputModifiers::NONE);
        made.stage.window.mouse_up(place, MouseButton::Left, RawInputModifiers::NONE);
        settle();
        assert_eq!(
            (made.shown("B4"), names.rows().text(2, 1), item("Share").shown_text()),
            ("10".into(), "10".into(), "0.5".into())
        );
        assert_eq!(names.rows().current(), Some(1));

        // A text goes into its cell when the focus leaves it, and its steps are undone like others.
        let input = all_of::<TextBox>(made.home.desk()).pop().unwrap();
        input.focus();
        input.set_text(Some("12"));
        settle();
        assert_eq!(made.shown("D2"), "0.5");
        made.stage.window.key_press(Key::Tab, RawInputModifiers::NONE, PhysicalKey::None, None);
        settle();
        assert_eq!(made.shown("D2"), "12");
        made.session().undo();
        settle();
        assert_eq!(made.shown("D2"), "0.5");
        made.close();
    });
}
