//! The editor as a user works with it.

use super::files::Mark;
use super::{CodeWindow, EditorDocument, EditorHost, EditorPane, VisualBasicCommand as C, VisualBasicEditor};
use crate::tests::{controls, run, settle, Surface};
use crate::{Desk, MacroAction, MacroRunner, RunnerEnvironment};
use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{Button, ComboBox, Control, ListBox, TextBlock, TextBox, Window};
use ferroui_edit::CompletionWindow;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_visualbasic_forms::{classic_library, standard_objects, ApplicationInfo};
use ferroui_visualbasic_host::{MacroApplication, MacroError, Macros, Scope};
use ferroui_visualbasic_project::{ProjectKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Library, NoEnvironment};
use std::cell::Cell;
use std::rc::Rc;

const NONE: RawInputModifiers = RawInputModifiers::NONE;
const CONTROL: RawInputModifiers = RawInputModifiers::CONTROL;
const SHIFT: RawInputModifiers = RawInputModifiers::SHIFT;

/// What the macros have from the application.
struct Printing(Rc<RunnerEnvironment>, Vec<Rc<Library>>);

impl MacroApplication for Printing {
    fn libraries(&self) -> Vec<Rc<Library>> {
        self.1.clone()
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.0.clone()
    }
}

/// An application with one document.
struct Host {
    macros: Rc<Macros>,
    saved: Cell<usize>,
}

impl EditorHost for Host {
    fn title(&self) -> String {
        "Test".to_owned()
    }

    fn documents(&self) -> Vec<EditorDocument> {
        vec![EditorDocument { title: "Book1".to_owned(), macros: self.macros.clone() }]
    }

    fn save(&self, _: &Rc<Macros>) {
        self.saved.set(self.saved.get() + 1);
    }
}

pub(super) struct Stage {
    pub window: Ref<Window>,
    desk: Ref<Desk>,
    pub editor: Rc<VisualBasicEditor>,
    host: Rc<Host>,
}

/// A window with nothing but the editor, and a project with the module `Module1`.
pub(super) fn stage(code: &str) -> Stage {
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.push(ProjectModule::standard("Module1", code));
    stage_of(project)
}

/// A window with nothing but the editor.
pub(super) fn stage_of(project: VisualBasicProject) -> Stage {
    let environment = RunnerEnvironment::new(Rc::new(NoEnvironment));
    let libraries = match project.kind {
        ProjectKind::Macros => Vec::new(),
        _ => vec![standard_objects(), classic_library(&Rc::new(ApplicationInfo::default()))],
    };
    let macros = Macros::new(Rc::new(Printing(environment.clone(), libraries)));
    macros.set_project(Some(project));
    macros.set_enabled(true);
    let desk = Desk::new();
    let runner = MacroRunner::new(&desk, Rc::new(Surface::default()));
    environment.follow(&runner);
    let host = Rc::new(Host { macros, saved: Cell::new(0) });
    let editor = VisualBasicEditor::new(&runner, host.clone());
    let root = ferroui_controls::Panel::new();
    root.children().add(editor.control());
    root.children().add(desk.clone());
    let window = Window::new();
    window.set_width(1100.0);
    window.set_height(760.0);
    window.set_content(Some(Rc::new(root.into_ref() as Ref<Control>)));
    window.show();
    runner.add_desk(editor.desk());
    settle();
    Stage { window, desk, editor, host }
}

impl Stage {
    pub(super) fn open(&self, module: &str) -> Rc<CodeWindow> {
        let project = self.editor.project_of(&self.host.macros).unwrap();
        let window = self.editor.open_code(&project, module).unwrap();
        window.focus();
        settle();
        window
    }

    pub(super) fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.window.key_press(key, modifiers, PhysicalKey::None, None);
        self.window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    pub(super) fn write(&self, text: &str) {
        for character in text.chars() {
            if character == '\n' {
                self.key(Key::Enter, NONE);
            } else {
                self.window.key_text_input(&character.to_string());
                settle();
            }
        }
    }

    pub(super) fn run(&self, command: C) {
        assert!(self.editor.is_enabled(command), "{command:?} cannot be used");
        self.editor.execute(command);
        settle();
    }

    pub(super) fn code_of(&self, module: &str) -> String {
        self.editor.apply();
        let project = self.host.macros.project();
        project.as_ref().unwrap().modules.iter().find(|own| own.name == module).unwrap().code.clone()
    }

    pub(super) fn texts(&self, of: &Ref<Desk>) -> Vec<String> {
        controls::<TextBlock>(of).iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }

    /// Presses a button of a dialog of the editor.
    pub(super) fn press(&self, name: &str) {
        for desk in [self.editor.desk(), &self.desk] {
            let button = controls::<Button>(desk).into_iter().rev().find(|button| {
                button.content().and_then(|content| content.downcast_ref::<String>().cloned()).as_deref() == Some(name)
            });
            if let Some(button) = button {
                button.raise_event(&ferroui_base::interactivity::RoutedEventArgs::with_event(Button::click_event()));
                return settle();
            }
        }
        panic!("no button {name} in {:?} {:?}", self.texts(self.editor.desk()), self.texts(&self.desk));
    }

    /// The line with the statement that comes next, from 1.
    fn line(&self, window: &CodeWindow) -> usize {
        let place = window.paint.execution.borrow().clone().expect("the program stands");
        window.file.document.get_line_by_offset(place.start).unwrap().line_number
    }

    fn value(&self, expression: &str) -> String {
        self.editor.value_of(&self.host.macros, expression).unwrap_or_else(|| "-".to_owned())
    }

    pub(super) fn close(self) {
        self.window.close();
        settle();
    }
}

const STEPS: &str = "Public total As Long

Sub Main()
    Dim i As Long
    For i = 1 To 3
        total = total + Twice(i)
    Next
    Debug.Print \"total\"; total
End Sub

Function Twice(ByVal number As Long) As Long
    Twice = number * 2
End Function
";

#[test]
fn a_program_stops_and_goes_on_step_by_step() {
    run(|| {
        let stage = stage(STEPS);
        let window = stage.open("Module1");
        window.go_to(window.file.document.get_line_by_number(6).unwrap().offset);
        stage.key(Key::F9, NONE);
        assert_eq!(window.file.lines_with(Mark::Breakpoint), [6]);
        stage.key(Key::F5, NONE);
        assert!(stage.editor.standing().is_some(), "{:?}", stage.texts(&stage.desk));
        assert_eq!(stage.line(&window), 6);
        assert_eq!((stage.value("i"), stage.value("total"), stage.value("nothing_")), ("1".into(), "0".into(), "Empty".into()));
        // Into the function, and out of it again.
        stage.key(Key::F8, NONE);
        assert_eq!(stage.line(&window), 11);
        stage.key(Key::F8, NONE);
        assert_eq!((stage.line(&window), stage.value("number"), stage.value("i")), (12, "1".into(), "Empty".into()));
        stage.key(Key::F8, CONTROL | SHIFT);
        // The rest of the statement that called it, and the next one.
        let line = stage.line(&window);
        assert!(line == 6 || line == 7, "line {line}");
        if line == 6 {
            stage.key(Key::F8, SHIFT);
        }
        assert_eq!((stage.line(&window), stage.value("total")), (7, "2".into()));
        // The breakpoint again, and over the function.
        stage.key(Key::F5, NONE);
        assert_eq!((stage.line(&window), stage.value("i")), (6, "2".into()));
        stage.key(Key::F8, SHIFT);
        assert_eq!((stage.line(&window), stage.value("total")), (7, "6".into()));
        stage.run(C::ClearBreakpoints);
        stage.key(Key::F5, NONE);
        assert!(!stage.editor.runner().is_running());
        assert!(window.paint.execution.borrow().is_none());
        assert_eq!(stage.host.macros.with_machine(|machine| machine.globals_of(0).len()), Some(1));
        stage.close();
    });
}

#[test]
fn lines_run_at_once() {
    run(|| {
        let stage = stage(STEPS);
        let window = stage.open("Module1");
        stage.run(C::ImmediateWindow);
        stage.write("?Twice(21)\n");
        let text = || {
            let tools = stage.editor.tools.borrow();
            tools.as_ref().unwrap().printed()
        };
        assert_eq!(text(), "?Twice(21)\n 42 \n");
        stage.write("total = 5\n?total + 1\n");
        assert!(text().ends_with("?total + 1\n 6 \n"), "{:?}", text());
        stage.write("?1/0\n");
        assert!(stage
            .texts(&stage.desk)
            .iter()
            .chain(&stage.texts(stage.editor.desk()))
            .any(|own| own.contains("Division by zero")));
        stage.press("OK");
        // Where a program stands, a line sees its variables, and the program stays there.
        window.toggle_breakpoint(7);
        window.go_to(window.file.document.get_line_by_number(4).unwrap().offset);
        stage.run(C::Run);
        assert_eq!(stage.line(&window), 7);
        stage.run(C::ImmediateWindow);
        stage.write("i = 3\n?i * 10\n");
        assert!(text().ends_with("?i * 10\n 30 \n"), "{:?}", text());
        assert!(stage.editor.standing().is_some());
        assert_eq!((stage.line(&window), stage.value("i")), (7, "3".into()));
        stage.run(C::Run);
        assert!(!stage.editor.runner().is_running());
        assert!(text().ends_with("total 7 \n"), "{:?}", text());
        stage.close();
    });
}

#[test]
fn an_error_shows_its_statement() {
    run(|| {
        let stage = stage("Sub Main()\n    Dim a(2) As Long, i As Long\n    i = 7\n    a(i) = 1\n    i = 0\nEnd Sub\n");
        let window = stage.open("Module1");
        stage.run(C::Run);
        assert!(stage.texts(&stage.desk).iter().chain(&stage.texts(stage.editor.desk())).any(|own| own.contains("Subscript")));
        stage.press("Debug");
        assert_eq!((stage.line(&window), stage.value("i")), (4, "7".into()));
        // The value is made right, and the same statement runs again.
        let evaluate = |text: &str| stage.host.macros.evaluate(Scope::Procedure(0), 0, text);
        assert!(matches!(evaluate("a(9)"), Err(MacroError::Failed(error)) if error.number == 9));
        stage.run(C::ImmediateWindow);
        stage.write("i = 2\n");
        stage.run(C::StepInto);
        assert_eq!((stage.line(&window), stage.value("a(2)")), (5, "1".into()));
        stage.run(C::Reset);
        assert!(!stage.editor.runner().is_running());
        stage.close();
    });
}

#[test]
fn watches_stop_a_program() {
    run(|| {
        let stage = stage(STEPS);
        let window = stage.open("Module1");
        let at = window.file.document.text().find("total = ").unwrap();
        window.select(at..at + 5);
        stage.run(C::AddWatch);
        let changes = controls::<ferroui_controls::RadioButton>(stage.editor.desk())
            .into_iter()
            .find(|own| own.content().and_then(|own| own.downcast_ref::<String>().cloned()).unwrap().contains("Changes"));
        changes.unwrap().set_is_checked(Some(true));
        stage.press("OK");
        assert!(stage.editor.is_pane_shown(EditorPane::Watches));
        window.go_to(window.file.document.get_line_by_number(4).unwrap().offset);
        stage.run(C::Run);
        // Once for each change: what ran last is the line before.
        for total in ["2", "6", "12"] {
            assert_eq!((stage.line(&window), stage.value("total")), (7, total.into()));
            stage.run(C::Run);
        }
        assert!(!stage.editor.runner().is_running());
        stage.close();
    });
}

#[test]
fn code_is_written_with_help() {
    run(|| {
        let stage = stage("");
        let window = stage.open("Module1");
        stage.write("sub main\n");
        assert_eq!(window.file.document.text(), "Sub main()\n\nEnd Sub");
        stage.write("dim amount as lon");
        let list = CompletionWindow::active_for(&window.editor).expect("the names are listed");
        assert!(list.selected_item().is_some());
        stage.key(Key::Tab, NONE);
        stage.write("\namount=Len(");
        assert!(window.has_insight(), "the function shows its arguments");
        stage.write("\"ab\")+1\n");
        assert_eq!(
            window.file.document.text(),
            "Sub main()\ndim amount as Long\namount = Len(\"ab\") + 1\n\nEnd Sub".replace("dim amount as", "Dim amount As")
        );
        assert!(window.paint.flaws.borrow().is_empty());
        stage.write("amount = (2 +\n");
        stage.editor.look();
        assert_eq!(window.paint.flaws.borrow().len(), 1);
        stage.run(C::Undo);
        assert_eq!(stage.code_of("Module1").lines().next(), Some("Sub main()"));
        stage.close();
    });
}

#[test]
fn a_change_ends_the_program_that_stands() {
    run(|| {
        let stage = stage(STEPS);
        let window = stage.open("Module1");
        window.go_to(window.file.document.get_line_by_number(4).unwrap().offset);
        stage.run(C::StepInto);
        assert_eq!(stage.line(&window), 3);
        let before = window.file.document.text();
        stage.write("x");
        assert_eq!(window.file.document.text(), before);
        assert!(stage.texts(stage.editor.desk()).iter().any(|own| own.contains("reset your project")));
        stage.press("Cancel");
        assert!(stage.editor.standing().is_some());
        window.focus();
        stage.key(Key::Back, NONE);
        stage.press("OK");
        assert!(!stage.editor.runner().is_running());
        assert_eq!(window.file.document.text(), before);
        window.focus();
        stage.write("x");
        assert_ne!(window.file.document.text(), before);
        stage.close();
    });
}

#[test]
fn modules_come_and_go() {
    run(|| {
        let stage = stage(STEPS);
        stage.open("Module1");
        stage.run(C::InsertClass);
        let window = stage.editor.code().unwrap();
        assert_eq!(&*window.file.name(), "Class1");
        stage.write("Public Name As String\n");
        let project = stage.editor.project_of(&stage.host.macros).unwrap();
        assert!(stage.editor.rename_module(&project, "Class1", "Module1").is_err());
        assert!(stage.editor.rename_module(&project, "Class1", "1st").is_err());
        stage.editor.rename_module(&project, "Class1", "Person").unwrap();
        settle();
        assert_eq!(&*window.file.name(), "Person");
        assert!(stage.code_of("Person").contains("Public Name As String"));
        // The names of both lists above the code.
        let lists: Vec<String> = controls::<ComboBox>(&window.control())
            .iter()
            .filter_map(|list| list.selected_item()?.downcast_ref::<String>().cloned())
            .collect();
        assert_eq!(lists, ["(General)", "(Declarations)"]);
        stage.run(C::RemoveModule);
        stage.press("No");
        assert_eq!(stage.host.macros.project().as_ref().unwrap().modules.len(), 1);
        assert_eq!(&*stage.editor.code().unwrap().file.name(), "Module1");
        let data = b"Attribute VB_Name = \"Helpers\"\r\nPublic Function One()\r\nOne = 1\r\nEnd Function\r\n";
        stage.editor.import_module(&stage.host.macros, "Helpers.bas", data, None);
        settle();
        assert_eq!(stage.code_of("Helpers"), "Public Function One()\nOne = 1\nEnd Function\n");
        stage.run(C::Save);
        assert_eq!(stage.host.saved.get(), 1);
        stage.close();
    });
}

#[test]
fn names_are_found() {
    run(|| {
        let stage = stage(STEPS);
        let window = stage.open("Module1");
        let text = window.file.document.text();
        let call = text.find("Twice(i)").unwrap();
        window.go_to(call + 2);
        stage.run(C::Definition);
        let caret = window.editor.caret_offset();
        assert_eq!(window.file.document.get_line_by_offset(caret).unwrap().line_number, 11);
        stage.run(C::LastPosition);
        assert_eq!(window.editor.caret_offset(), call + 2);
        stage.key(Key::F, CONTROL);
        controls::<TextBox>(stage.editor.desk())[0].set_text(Some("TOTAL"));
        settle();
        stage.press("Find Next");
        assert_eq!(window.editor.selected_text().unwrap(), "total");
        stage.key(Key::Escape, NONE);
        assert!(stage.editor.desk().windows().is_empty());
        stage.run(C::ObjectBrowser);
        assert!(stage.editor.code().is_none());
        assert!(controls::<ListBox>(&stage.editor.control()).len() >= 2);
        stage.run(C::CloseWindow);
        assert!(stage.editor.code().is_some());
        stage.close();
    });
}

#[test]
fn the_list_of_macros_edits_and_makes_them() {
    run(|| {
        let stage = stage(STEPS);
        stage.editor.act(MacroAction::Edit, &stage.host.macros, "Main");
        settle();
        let window = stage.editor.code().unwrap();
        assert_eq!(window.file.document.get_line_by_offset(window.editor.caret_offset()).unwrap().line_number, 4);
        stage.editor.act(MacroAction::Create, &stage.host.macros, "Newer");
        settle();
        stage.write("    Main");
        assert!(
            stage.code_of("Module1").ends_with("End Function\n\nSub Newer()\n    Main\nEnd Sub\n"),
            "{}",
            stage.code_of("Module1")
        );
        stage.editor.act(MacroAction::StepInto, &stage.host.macros, "Newer");
        settle();
        assert_eq!(stage.line(&window), 15);
        stage.run(C::Reset);
        stage.close();
    });
}
