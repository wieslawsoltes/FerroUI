//! What macros can use of the world, with the output of `Debug.Print` for the debugger.

use crate::runner::MacroRunner;
use ferroui_visualbasic_runtime::{Environment, FileSystem, Object, Outcome, Value};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The environment of an application, whose output goes to the debugger of the runner as well. The
/// local time is that of the computer where the environment has none.
pub struct RunnerEnvironment {
    own: Rc<dyn Environment>,
    runner: RefCell<Weak<MacroRunner>>,
}

impl RunnerEnvironment {
    pub fn new(own: Rc<dyn Environment>) -> Rc<Self> {
        Rc::new(Self { own, runner: RefCell::default() })
    }

    /// Says which runner has the debugger.
    pub fn follow(&self, runner: &Rc<MacroRunner>) {
        *self.runner.borrow_mut() = Rc::downgrade(runner);
    }
}

impl Environment for RunnerEnvironment {
    fn now(&self) -> f64 {
        let now = self.own.now();
        if now == 0.0 {
            crate::runner::now()
        } else {
            now
        }
    }

    fn print(&self, line: &str) {
        self.own.print(line);
        if let Some(runner) = self.runner.borrow().upgrade() {
            runner.print(line);
        }
    }

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        self.own.files()
    }

    fn global_object(&self, library: &str, class: &str) -> Option<Object> {
        self.own.global_object(library, class)
    }

    fn object_of_module(&self, module: &str) -> Option<Object> {
        self.own.object_of_module(module)
    }

    fn create_object(&self, class: &str) -> Outcome<Object> {
        self.own.create_object(class)
    }

    fn get_object(&self, path: &str, class: &str) -> Outcome<Object> {
        self.own.get_object(path, class)
    }

    fn call_declared(&self, library: &str, function: &str, arguments: &mut [Value]) -> Outcome {
        self.own.call_declared(library, function, arguments)
    }

    fn start_program(&self, command: &str, style: i32) -> Outcome<f64> {
        self.own.start_program(command, style)
    }

    fn variable(&self, name: &str) -> Option<String> {
        self.own.variable(name)
    }

    fn setting(&self, application: &str, section: &str, key: &str) -> Option<String> {
        self.own.setting(application, section, key)
    }

    fn settings(&self, application: &str, section: &str) -> Vec<(String, String)> {
        self.own.settings(application, section)
    }

    fn change_setting(&self, application: &str, section: Option<&str>, key: Option<&str>, value: Option<&str>) -> Outcome<()> {
        self.own.change_setting(application, section, key, value)
    }

    fn beep(&self) {
        self.own.beep();
    }

    fn send_keys(&self, keys: &str) -> Outcome<()> {
        self.own.send_keys(keys)
    }

    fn activate(&self, title: &str) -> Outcome<()> {
        self.own.activate(title)
    }

    fn command_line(&self) -> String {
        self.own.command_line()
    }
}
