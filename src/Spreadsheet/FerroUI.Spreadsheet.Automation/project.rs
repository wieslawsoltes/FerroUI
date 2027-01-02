//! The macros of a workbook in the world of the application.

use crate::sheets::sheet_object;
use crate::{application, Book, Excel};
use ferroui_spreadsheet_core::SheetKind;
use ferroui_visualbasic_host::{office_library, MacroApplication};
use ferroui_visualbasic_project::{ModuleKind, ProjectModule, CHART_BASE, WORKBOOK_BASE};
use ferroui_visualbasic_runtime::{Environment, FileSystem, Library, Object, Outcome, Value};
use std::rc::Rc;

impl Excel {
    /// What the macros of the workbook with this number run with, for
    /// [`Macros::new`](ferroui_visualbasic_host::Macros::new).
    pub fn application_of(&self, book: u64) -> Rc<dyn MacroApplication> {
        Rc::new(BookApplication { excel: self.clone(), book })
    }
}

struct BookApplication {
    excel: Excel,
    book: u64,
}

impl MacroApplication for BookApplication {
    fn libraries(&self) -> Vec<Rc<Library>> {
        let office = self.excel.0.office.get_or_init(office_library);
        vec![self.excel.library(), office.clone()]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(World { excel: self.excel.clone(), book: self.book, base: self.excel.host().environment() })
    }

    fn class_of(&self, module: &ProjectModule) -> Option<(&'static str, &'static str)> {
        if module.kind != ModuleKind::Document {
            return None;
        }
        Some((
            "Excel",
            match module.base().as_deref() {
                Some(WORKBOOK_BASE) => "Workbook",
                Some(CHART_BASE) => "Chart",
                _ => "Worksheet",
            },
        ))
    }

    #[cfg(feature = "forms")]
    fn form_data(&self) -> Option<Rc<dyn ferroui_visualbasic_forms::FormData>> {
        Some(Rc::new(crate::bound::BoundCells { excel: self.excel.clone(), book: self.book }))
    }

    fn changed(&self) {
        self.excel.host().macros_changed(self.book);
    }
}

/// The world of the macros of one workbook: that of the host, and the objects of the application.
struct World {
    excel: Excel,
    book: u64,
    base: Rc<dyn Environment>,
}

impl World {
    fn own_book(&self) -> Option<Rc<dyn Book>> {
        self.excel.book(self.book)
    }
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
            ("Excel", "Application") => Some(application::object(&self.excel)),
            ("Excel", "Workbook") => Some(self.excel.book_object(&self.own_book()?)),
            _ => self.base.global_object(library, class),
        }
    }

    fn object_of_module(&self, module: &str) -> Option<Object> {
        let book = self.own_book()?;
        let of_book = book.macros()?.project().as_ref().and_then(|project| project.module(module)?.base());
        if of_book.as_deref() == Some(WORKBOOK_BASE) {
            return Some(self.excel.book_object(&book));
        }
        let sheet = self.excel.read(&book, |workbook| {
            let own = |name: &Option<std::sync::Arc<str>>| name.as_ref().is_some_and(|name| name.eq_ignore_ascii_case(module));
            let found = workbook.sheets().find(|sheet| own(&sheet.code_name));
            // A workbook that no macros were written for before has no such names yet.
            let plain = workbook.sheets().find(|sheet| {
                sheet.code_name.is_none() && sheet.kind != SheetKind::Other && sheet.name.eq_ignore_ascii_case(module)
            });
            found.or(plain).map(|sheet| sheet.id)
        });
        Some(sheet_object(&self.excel, &book, sheet.ok()??))
    }

    fn create_object(&self, class: &str) -> Outcome<Object> {
        // The application itself: macros that are written for another program start it that way.
        if class.to_lowercase().starts_with("excel.application") {
            return Ok(application::object(&self.excel));
        }
        self.base.create_object(class)
    }

    fn get_object(&self, path: &str, class: &str) -> Outcome<Object> {
        if path.is_empty() && class.to_lowercase().starts_with("excel.application") {
            return Ok(application::object(&self.excel));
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

    fn change_setting(&self, application: &str, section: Option<&str>, key: Option<&str>, value: Option<&str>) -> Outcome<()> {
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
