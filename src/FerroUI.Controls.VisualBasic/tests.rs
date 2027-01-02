//! Macros of a document without an application.

use crate::{Desk, MacroAction, MacroList, MacroListOptions, MacroRunner, MacroSurface, NameCheck, NewMacro, RecordOptions};
use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, ObjectType, Ref, Visual};
use ferroui_controls::{AppBuilder, Application, Button, Control, TextBlock, TextBox, Window};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_visualbasic_host::{MacroApplication, Macros};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Fault, Library, NoEnvironment, Request};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

pub(crate) fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
                .after_setup(|_| Application::current().unwrap().styles().add(FluentTheme::new().as_style()))
        })
    });
    session.dispatch(test, CancellationToken::none()).wait().expect("the test runs to its end");
}

pub(crate) fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

struct Plain;

impl MacroApplication for Plain {
    fn libraries(&self) -> Vec<Rc<Library>> {
        let mut library = Library::new("Plain", "Plain");
        library.module("Global", |module| {
            module.function("AskSomething()", |_| Err(Fault::ask(Request::Host(Rc::new("Nobody knows this")))));
        });
        vec![Rc::new(library)]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(NoEnvironment)
    }
}

#[derive(Default)]
pub(crate) struct Surface {
    finished: Cell<usize>,
}

impl MacroSurface for Surface {
    fn title(&self) -> String {
        "Test".to_owned()
    }

    fn finished(&self) {
        self.finished.set(self.finished.get() + 1);
    }
}

/// A window with a desk, and a project with one module.
struct Stage {
    window: Ref<Window>,
    desk: Ref<Desk>,
    runner: Rc<MacroRunner>,
    surface: Rc<Surface>,
    macros: Rc<Macros>,
    results: Rc<RefCell<Vec<String>>>,
}

fn stage(code: &str) -> Stage {
    let desk = Desk::new();
    let window = Window::new();
    window.set_width(800.0);
    window.set_height(600.0);
    window.set_content(Some(Rc::new((&desk).into_ref() as Ref<Control>)));
    window.show();
    settle();
    let surface = Rc::new(Surface::default());
    let runner = MacroRunner::new(&desk, surface.clone());
    let macros = Macros::new(Rc::new(Plain));
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.push(ProjectModule::standard("Module1", code));
    macros.set_project(Some(project));
    macros.set_enabled(true);
    Stage { window, desk, runner, surface, macros, results: Rc::default() }
}

/// The controls of a type below another, in the order of the tree.
pub(crate) fn controls<T: ObjectType>(of: &Visual) -> Vec<Ref<T>> {
    of.get_visual_descendants().filter_map(|visual| visual.cast::<T>()).collect()
}

impl Stage {
    fn run(&self, name: &str) {
        let results = self.results.clone();
        self.runner.run_then(&self.macros, name, Vec::new(), move |result| {
            results.borrow_mut().push(match result {
                Ok(value) => value.to_str().unwrap_or_default(),
                Err(error) => format!("error {}", error.number),
            });
        });
        settle();
    }

    fn texts(&self) -> Vec<String> {
        let texts = controls::<TextBlock>(&self.desk);
        texts.iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }

    /// Presses a button of the desk.
    fn press(&self, name: &str) {
        let button = controls::<Button>(&self.desk).into_iter().rev().find(|button| {
            button.content().and_then(|content| content.downcast_ref::<String>().cloned()).as_deref() == Some(name)
        });
        let button = button.unwrap_or_else(|| panic!("no button {name} in {:?}", self.texts()));
        assert!(button.is_enabled(), "{name} cannot be pressed");
        button.raise_event(&ferroui_base::interactivity::RoutedEventArgs::with_event(Button::click_event()));
        settle();
    }

    fn type_in(&self, at: usize, text: &str) {
        controls::<TextBox>(&self.desk)[at].set_text(Some(text));
        settle();
    }

    fn key(&self, key: Key) {
        self.window.key_press(key, RawInputModifiers::NONE, PhysicalKey::None, None);
        settle();
    }

    fn close(self) {
        self.window.close();
    }
}

#[test]
fn a_macro_asks_and_goes_on() {
    run(|| {
        let stage = stage(
            "Function Main()\nDim name As String\nname = InputBox(\"Your name?\", , \"Ada\")\n\
             If MsgBox(\"Greet \" & name & \"?\", vbYesNo + vbQuestion, \"Greeting\") = vbYes Then Main = \"Hello \" & name\nEnd Function",
        );
        stage.run("Main");
        assert_eq!(stage.desk.windows().len(), 1);
        assert_eq!(stage.desk.front().unwrap().title(), "Test");
        stage.type_in(0, "Grace");
        stage.key(Key::Enter);
        assert_eq!(stage.desk.front().unwrap().title(), "Greeting");
        assert!(stage.texts().contains(&"Greet Grace?".to_owned()), "{:?}", stage.texts());
        // There is no Cancel, so the box cannot be closed.
        stage.key(Key::Escape);
        assert_eq!(stage.desk.windows().len(), 1);
        stage.press("Yes");
        assert!(stage.desk.windows().is_empty());
        assert_eq!(*stage.results.borrow(), ["Hello Grace"]);
        assert_eq!(stage.surface.finished.get(), 1);
        stage.close();
    });
}

#[test]
fn an_error_ends_the_macro_and_its_variables() {
    run(|| {
        let stage = stage(
            "Dim count As Long\nSub Fail()\ncount = 5\nDim a(3) As Long\na(count) = 1\nEnd Sub\n\
             Function Count_()\nCount_ = count\nEnd Function",
        );
        stage.run("Fail");
        assert!(stage.texts().iter().any(|text| text.contains("'9'") && text.contains("Subscript")), "{:?}", stage.texts());
        stage.press("End");
        stage.run("Count_");
        assert_eq!(*stage.results.borrow(), ["error 9", "0"]);
        assert!(!stage.runner.is_running());
        stage.close();
    });
}

#[test]
fn a_question_that_nobody_can_answer_is_an_error() {
    run(|| {
        let code = "Function Main()\nOn Error Resume Next\nAskSomething\nMain = Err.Number\nAskSomething\nEnd Function";
        let stage = stage(code);
        stage.run("Main");
        settle();
        assert_eq!(*stage.results.borrow(), ["445"]);
        assert!(!stage.runner.is_running());
        stage.close();
    });
}

#[test]
fn a_long_macro_can_be_interrupted() {
    run(|| {
        let stage = stage("Sub Forever()\nDo\nLoop\nEnd Sub");
        let results = stage.results.clone();
        stage.runner.run_then(&stage.macros, "Forever", Vec::new(), move |_| results.borrow_mut().push("done".into()));
        assert!(stage.runner.is_running());
        // Escape goes to what covers the application while the macro runs.
        stage.window.key_press(Key::Escape, RawInputModifiers::NONE, PhysicalKey::None, None);
        assert!(stage.texts().iter().any(|text| text.contains("interrupted")), "{:?}", stage.texts());
        stage.press("End");
        assert!(!stage.runner.is_running());
        assert!(stage.results.borrow().is_empty());
        stage.close();
    });
}

#[test]
fn a_macro_gives_way_to_the_user() {
    run(|| {
        let stage = stage("Dim is_over As Boolean\nFunction Main()\nDo Until is_over\nDoEvents\nMain = Main + 1\nLoop\nEnd Function\nSub Finish()\nis_over = True\nEnd Sub");
        let results = stage.results.clone();
        let done = move |result: Result<ferroui_visualbasic_runtime::Value, _>| {
            results.borrow_mut().push(result.ok().and_then(|value| value.to_str().ok()).unwrap_or_default());
        };
        stage.runner.run_then(&stage.macros, "Main", Vec::new(), done);
        settle();
        assert!(stage.runner.is_running());
        stage.runner.run(&stage.macros, "Finish", Vec::new());
        settle();
        assert!(!stage.runner.is_running());
        assert!(stage.results.borrow()[0].parse::<u32>().unwrap() > 1);
        stage.close();
    });
}

#[test]
fn the_list_runs_and_removes_macros() {
    run(|| {
        let stage =
            stage("Sub Alpha()\nMsgBox \"alpha\"\nEnd Sub\n\n'Of beta\nSub Beta()\nEnd Sub\n\nPrivate Sub Hidden()\nEnd Sub\n");
        let actions: Rc<RefCell<Vec<(MacroAction, String)>>> = Rc::default();
        let taken = actions.clone();
        let options = |taken: Rc<RefCell<Vec<(MacroAction, String)>>>| MacroListOptions {
            documents: vec![("Book1".to_owned(), stage.macros.clone())],
            act: Some(Rc::new(move |action, _, name| taken.borrow_mut().push((action, name.to_owned())))),
            ..MacroListOptions::default()
        };
        let list = MacroList::show(&stage.runner, options(taken.clone())).unwrap();
        settle();
        assert_eq!(list.names(), ["Alpha", "Beta"]);
        stage.press("Run");
        assert!(stage.texts().contains(&"alpha".to_owned()));
        stage.press("OK");
        assert!(stage.desk.windows().is_empty());

        let list = MacroList::show(&stage.runner, options(taken.clone())).unwrap();
        settle();
        stage.type_in(0, "beta");
        stage.press("Delete");
        stage.press("Yes");
        assert_eq!(list.names(), ["Alpha"]);
        let code = stage.macros.project().as_ref().unwrap().modules[0].code.clone();
        assert!(!code.contains("Beta") && code.contains("Alpha") && code.contains("Hidden"), "{code}");
        stage.type_in(0, "Gamma");
        stage.press("Create");
        assert_eq!(*actions.borrow(), [(MacroAction::Create, "Gamma".to_owned())]);
        assert!(stage.desk.windows().is_empty());
        stage.close();
    });
}

#[test]
fn a_macro_gets_a_key_and_a_description() {
    run(|| {
        let stage = stage("Sub Alpha()\nEnd Sub\n");
        let options =
            MacroListOptions { documents: vec![("Book1".to_owned(), stage.macros.clone())], ..MacroListOptions::default() };
        MacroList::show(&stage.runner, options).unwrap();
        settle();
        stage.press("Options…");
        let count = controls::<TextBox>(&stage.desk).len();
        stage.type_in(count - 2, "K");
        stage.type_in(count - 1, "Says alpha");
        stage.press("OK");
        let own = &stage.macros.list()[0];
        assert_eq!((own.key, own.description.as_str()), (Some('K'), "Says alpha"));
        stage.close();
    });
}

#[test]
fn a_new_macro_needs_a_good_name() {
    run(|| {
        let stage = stage("Sub Alpha()\nEnd Sub\n");
        let asked: Rc<RefCell<Vec<NewMacro>>> = Rc::default();
        let (taken, macros) = (asked.clone(), stage.macros.clone());
        let check = move |made: &NewMacro| {
            let is_taken = macros.project().as_ref().is_some_and(|project| project.module_with(&made.name).is_some());
            if is_taken {
                NameCheck::Taken
            } else {
                NameCheck::Free
            }
        };
        let places = vec!["This Document".to_owned(), "New Document".to_owned()];
        let options = RecordOptions { name: "Macro1".to_owned(), places, has_key: true, check: Rc::new(check) };
        options.ask(&stage.desk, move |made| taken.borrow_mut().push(made));
        settle();
        for bad in ["", "1st", "two words", "Next"] {
            stage.type_in(0, bad);
            stage.press("OK");
            assert_eq!(stage.desk.windows().len(), 2, "{bad} is a name");
            stage.press("OK");
        }
        stage.type_in(0, "alpha");
        stage.type_in(1, "K");
        stage.press("OK");
        stage.press("No");
        assert!(asked.borrow().is_empty());
        stage.press("OK");
        stage.press("Yes");
        assert!(stage.desk.windows().is_empty());
        let wanted = NewMacro { name: "alpha".to_owned(), key: Some('K'), ..NewMacro::default() };
        assert_eq!(*asked.borrow(), [wanted]);
        stage.close();
    });
}
