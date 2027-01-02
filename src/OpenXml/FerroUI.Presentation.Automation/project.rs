//! The macros of a presentation in the world of the application.

use crate::{application, Deck, PowerPoint, LIBRARY};
use ferroui_visualbasic_host::{MacroApplication, Macros};
use ferroui_visualbasic_runtime::{Environment, FileSystem, Library, Object, Outcome, Value};
use std::rc::Rc;

impl PowerPoint {
    /// What the macros of the presentation with this number run with, for [`Macros::new`].
    pub fn application_of(&self, deck: u64) -> Rc<dyn MacroApplication> {
        Rc::new(Project { app: self.clone(), deck })
    }

    /// The macros of a presentation that has none yet.
    pub fn macros_of(&self, deck: u64) -> Rc<Macros> {
        Macros::new(self.application_of(deck))
    }
}

/// The presentation whose macro runs.
pub(crate) fn home_of(machine: &ferroui_visualbasic_runtime::Machine) -> Option<Rc<dyn Deck>> {
    let object = machine.environment().global_object(LIBRARY, "Presentation")?;
    object.downcast::<crate::presentations::PresentationObject>().map(|own| own.0.deck.clone())
}

struct Project {
    app: PowerPoint,
    deck: u64,
}

impl MacroApplication for Project {
    fn libraries(&self) -> Vec<Rc<Library>> {
        let office = self.app.0.office.get_or_init(ferroui_visualbasic_host::office_library);
        vec![self.app.library(), office.clone()]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(World { app: self.app.clone(), deck: self.deck, base: self.app.host().environment() })
    }

    fn changed(&self) {
        self.app.host().macros_changed(self.deck);
    }
}

/// The world of the macros of one presentation: that of the host, and the objects of the application.
struct World {
    app: PowerPoint,
    deck: u64,
    base: Rc<dyn Environment>,
}

fn is_application(class: &str) -> bool {
    class.to_lowercase().starts_with("powerpoint.application")
}

impl Environment for World {
    fn now(&self) -> f64 {
        self.base.now()
    }

    fn print(&self, line: &str) {
        self.base.print(line);
    }

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        self.base.files()
    }

    fn global_object(&self, library: &str, class: &str) -> Option<Object> {
        match (library, class) {
            (LIBRARY, "Application") => Some(application::object(&self.app)),
            (LIBRARY, "Presentation") => Some(self.app.presentation_object(&self.app.deck(self.deck)?)),
            _ => self.base.global_object(library, class),
        }
    }

    fn object_of_module(&self, module: &str) -> Option<Object> {
        self.base.object_of_module(module)
    }

    fn create_object(&self, class: &str) -> Outcome<Object> {
        // The application itself: macros that are written for another program start it that way.
        if is_application(class) {
            return Ok(application::object(&self.app));
        }
        self.base.create_object(class)
    }

    fn get_object(&self, path: &str, class: &str) -> Outcome<Object> {
        if path.is_empty() && is_application(class) {
            return Ok(application::object(&self.app));
        }
        self.base.get_object(path, class)
    }

    fn call_declared(&self, library: &str, function: &str, arguments: &mut [Value]) -> Outcome {
        self.base.call_declared(library, function, arguments)
    }

    fn start_program(&self, command: &str, style: i32) -> Outcome<f64> {
        self.base.start_program(command, style)
    }

    fn variable(&self, name: &str) -> Option<String> {
        self.base.variable(name)
    }

    fn setting(&self, application: &str, section: &str, key: &str) -> Option<String> {
        self.base.setting(application, section, key)
    }

    fn settings(&self, application: &str, section: &str) -> Vec<(String, String)> {
        self.base.settings(application, section)
    }

    fn change_setting(
        &self,
        application: &str,
        section: Option<&str>,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Outcome<()> {
        self.base.change_setting(application, section, key, value)
    }

    fn beep(&self) {
        self.base.beep();
    }

    fn send_keys(&self, keys: &str) -> Outcome<()> {
        self.base.send_keys(keys)
    }

    fn activate(&self, title: &str) -> Outcome<()> {
        self.base.activate(title)
    }

    fn command_line(&self) -> String {
        self.base.command_line()
    }
}
