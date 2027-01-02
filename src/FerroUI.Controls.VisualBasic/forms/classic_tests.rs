//! A program of Visual Basic 6 that a user works with.

use super::*;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_visualbasic_forms::{classic_library, standard_objects, ApplicationInfo, Mark};
use ferroui_visualbasic_runtime::Library;

const SKETCH: &str = include_str!("sketch.frm");

struct Program(Lines);

impl MacroApplication for Program {
    fn libraries(&self) -> Vec<Rc<Library>> {
        vec![standard_objects(), classic_library(&Rc::new(ApplicationInfo::default()))]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(Host(self.0.clone()))
    }
}

/// The program, whose form is shown.
fn program(form: &str) -> Stage {
    let (window, desk) = window();
    let lines = Lines::default();
    let macros = Macros::new(Rc::new(Program(lines.clone())));
    let mut read = |path: &str| {
        let text = match path {
            "Sketch.frm" => form.to_owned(),
            "Start.bas" => "Attribute VB_Name = \"Start\"\nSub Main()\nSketch.Show\nEnd Sub\n".to_owned(),
            _ => return None,
        };
        Some(text.replace('\n', "\r\n").into_bytes())
    };
    let project = "Type=Exe\r\nForm=Sketch.frm\r\nModule=Start; Start.bas\r\nStartup=\"Sub Main\"\r\nName=\"Sketching\"\r\n";
    macros.set_project(Some(VisualBasicProject::open(project.as_bytes(), &mut read).expect("a project")));
    started(window, desk, macros, lines)
}

impl Stage {
    /// Draws from one place of a control to another one.
    fn drag(&self, name: &str, from: (f64, f64), to: (f64, f64)) {
        let (from, to) = (self.at(name, from.0, from.1), self.at(name, to.0, to.1));
        self.window.mouse_move(from, RawInputModifiers::NONE);
        self.window.mouse_down(from, MouseButton::Left, RawInputModifiers::NONE);
        self.window.mouse_move(to, RawInputModifiers::LEFT_MOUSE_BUTTON);
        self.window.mouse_up(to, MouseButton::Left, RawInputModifiers::NONE);
        settle();
    }

    fn marks(&self, name: &str) -> usize {
        self.item(name).canvas().expect("a canvas").marks().len()
    }

    fn item_at(&self, name: &str, index: i16) -> FormItem {
        let same = |own: &FormItem| *own.name() == *name && own.index() == Some(index);
        self.form().controls().into_iter().find(same).expect("an item of an array")
    }
}

#[test]
fn the_user_draws_on_a_picture_box() {
    run(|| {
        let stage = program(SKETCH);
        assert!(!stage.runner.is_running(), "the program goes on when the form is shown");
        let before = stage.marks("Board");
        stage.drag("Board", (0.25, 0.5), (0.5, 0.5));
        assert_eq!(stage.lines(), ["down 1  84.25  138.5 "]);
        assert_eq!(stage.marks("Board"), before + 1);
        {
            let board = stage.item("Board");
            let marks = board.canvas().unwrap().marks();
            let Some(Mark::Line { from, to, stroke }) = marks.last() else { panic!("a line") };
            assert_eq!((from[1], to[1], stroke.width, stroke.color), (103.875, 103.875, 2, 0));
        }
        // With the third button a box comes when the mouse goes up.
        let place = {
            let tool = stage.runner.control_of(&stage.item_at("Tool", 2)).unwrap();
            tool.translate_point(Point::new(20.0, 8.0), &stage.window).unwrap()
        };
        stage.click_at(place);
        assert_eq!(stage.item_at("Tool", 2).is_checked(), Some(true));
        assert_eq!(stage.item_at("Tool", 0).is_checked(), Some(false));
        stage.drag("Board", (0.1, 0.6), (0.3, 0.8));
        assert!(matches!(stage.item("Board").canvas().unwrap().marks().last(), Some(Mark::Box { .. })));
    });
}

#[test]
fn menus_open_and_keys_choose_their_entries() {
    run(|| {
        let stage = program(SKETCH);
        stage.key_with(Key::N, RawInputModifiers::CONTROL);
        assert_eq!(stage.lines(), ["clear"]);
        // The menu that the program opens holds it until the user has chosen something.
        let place = stage.at("Board", 0.5, 0.5);
        stage.window.mouse_move(place, RawInputModifiers::NONE);
        stage.window.mouse_down(place, MouseButton::Right, RawInputModifiers::NONE);
        stage.window.mouse_up(place, MouseButton::Right, RawInputModifiers::NONE);
        settle();
        assert!(stage.runner.is_running());
        assert!(stage.lines().is_empty());
        stage.key(Key::Down);
        stage.key(Key::Down);
        stage.key(Key::Enter);
        assert!(!stage.runner.is_running());
        assert_eq!(stage.lines()[0], "color 1 ");
        assert_eq!(stage.item("Board").whole("ForeColor"), 0xFF);
        let checked: Vec<bool> = (0..3).map(|at| stage.item_at("mnuColors", at).flag("Checked")).collect();
        assert_eq!(checked, [false, true, false]);
        // Escape closes it, and the program goes on as well.
        stage.window.mouse_down(place, MouseButton::Right, RawInputModifiers::NONE);
        stage.window.mouse_up(place, MouseButton::Right, RawInputModifiers::NONE);
        settle();
        assert!(stage.runner.is_running());
        stage.key(Key::Escape);
        assert!(!stage.runner.is_running());
        assert_eq!(stage.lines().len(), 1);
    });
}

#[test]
fn timers_run_as_long_as_the_form_is_loaded() {
    run(|| {
        let stage = program(SKETCH);
        let ticks = || stage.item("Time").text("Caption").parse::<i32>().unwrap();
        let wait = |until: &dyn Fn() -> bool| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !until() && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(5));
                // The dispatcher looks at its timers when a job is done.
                Dispatcher::ui_thread().post_local(|| {}, DispatcherPriority::INPUT);
                settle();
            }
        };
        wait(&|| ticks() >= 2);
        let before = ticks();
        assert!(before >= 2);
        stage.desk.front().expect("the window of the form").request_close();
        settle();
        assert!(stage.runner.shown_forms().is_empty());
        assert!(!stage.runner.has_forms(&stage.macros));
        assert_eq!(stage.lines(), ["unload"]);
        // It can be shown again, and the variables of its module are still there.
        stage.runner.run(&stage.macros, "Main", Vec::new());
        settle();
        wait(&|| ticks() > before);
        assert!(ticks() > before);
    });
}

#[test]
fn the_user_gives_a_window_another_size() {
    run(|| {
        let code = "Private Sub Form_Resize()\nDebug.Print \"size\"; WindowState; ScaleWidth > 7200\nEnd Sub\n\
                    Private Sub Form_Paint()\nDebug.Print \"paint\"\nEnd Sub\n";
        let stage = program(&format!("{SKETCH}{code}"));
        assert_eq!(stage.lines(), ["size 0 False", "paint"]);
        let front = stage.desk.front().unwrap();
        front.set_state(crate::WindowState::Maximized);
        settle();
        assert_eq!(stage.lines(), ["size 2 True", "paint"]);
        assert_eq!(stage.form().whole("WindowState"), 2);
        front.set_state(crate::WindowState::Normal);
        settle();
        assert_eq!(stage.lines(), ["size 0 False"]);
        front.set_state(crate::WindowState::Minimized);
        settle();
        assert_eq!(stage.lines(), ["size 1 False"]);
    });
}
