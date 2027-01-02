//! The forms in the projects of documents.

use crate::MacroApplication;
use ferroui_visualbasic_forms::{office, DataObject, FormItem, PictureObject};
use ferroui_visualbasic_project::{ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, FileSystem, Object, Outcome, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// The class of a `DataObject`, which programs without a reference to its library make by it.
const DATA_OBJECT: &str = "new:{1C3B4210-F441-11CE-B9EA-00AA006B1A69}";

/// The form that a module describes. Controls that cannot be read are left out.
pub(crate) fn form_of(module: &ProjectModule) -> Option<FormItem> {
    let designer = module.designer.as_ref().filter(|_| module.kind == ModuleKind::Form)?;
    if !office::is_office(designer) {
        return None;
    }
    let opened = office::open(designer).unwrap_or_else(|_| {
        let mut empty = designer.clone();
        empty.streams.clear();
        office::open(&empty).unwrap_or(empty)
    });
    let form = FormItem::read(&opened);
    form.set_name(&module.name);
    Some(form)
}

/// The controls of a form with the library and the class of each.
pub(crate) fn parts_of(module: &ProjectModule) -> Option<Vec<(String, &'static str, &'static str)>> {
    let form = form_of(module)?;
    let part = |own: &FormItem| (own.name().to_string(), own.class().library, own.class().name);
    Some(form.controls().iter().map(part).collect())
}

/// What the macros can use of the world, with the forms of their project.
pub(crate) struct FormsEnvironment {
    pub own: Rc<dyn Environment>,
    pub application: Rc<dyn MacroApplication>,
    pub project: Rc<RefCell<Option<VisualBasicProject>>>,
}

impl Environment for FormsEnvironment {
    fn object_of_module(&self, name: &str) -> Option<Object> {
        let form = self.project.borrow().as_ref().and_then(|project| form_of(project.module(name)?));
        let Some(form) = form else { return self.own.object_of_module(name) };
        form.set_data(self.application.form_data());
        Some(Object::new(form))
    }

    fn create_object(&self, class: &str) -> Outcome<Object> {
        if class.eq_ignore_ascii_case(DATA_OBJECT) || class.eq_ignore_ascii_case("MSForms.DataObject") {
            return Ok(Object::new(DataObject::default()));
        }
        if class.eq_ignore_ascii_case("StdPicture") {
            return Ok(Object::new(PictureObject(Rc::from([]))));
        }
        self.own.create_object(class)
    }

    fn now(&self) -> f64 {
        self.own.now()
    }

    fn print(&self, line: &str) {
        self.own.print(line);
    }

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        self.own.files()
    }

    fn global_object(&self, library: &str, class: &str) -> Option<Object> {
        self.own.global_object(library, class)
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
