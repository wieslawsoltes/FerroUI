//! The editor for Visual Basic with the projects of the open workbooks.

use super::SpreadsheetMacros;
use crate::session::SpreadsheetSession;
use ferroui_controls::{TopLevel, Window};
use ferroui_controls_visualbasic::{EditorDocument, EditorHost, EditorOnDemand, EditorProperty, VisualBasicEditor};
use ferroui_spreadsheet_automation::Book;
use ferroui_spreadsheet_core::{DateSystem, SheetId, Visibility, Worksheet};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_project::WORKBOOK_BASE;
use std::rc::{Rc, Weak};

/// The application as the editor for Visual Basic sees it.
struct Projects(Weak<SpreadsheetMacros>);

/// What the property window calls the states of a worksheet.
const STATES: [(&str, Visibility); 3] = [
    ("-1 - xlSheetVisible", Visibility::Visible),
    ("0 - xlSheetHidden", Visibility::Hidden),
    ("2 - xlSheetVeryHidden", Visibility::VeryHidden),
];

const YES_OR_NO: [&str; 2] = ["True", "False"];

fn read_only(name: &str, value: impl Into<String>) -> EditorProperty {
    EditorProperty { is_read_only: true, ..EditorProperty::new(name, value) }
}

impl Projects {
    fn session_of(&self, macros: &Rc<Macros>) -> Option<Rc<SpreadsheetSession>> {
        let home = self.0.upgrade()?;
        let books = home.books.borrow();
        books.iter().find(|book| Rc::ptr_eq(&book.macros, macros)).map(|book| book.session.clone())
    }

    /// Does something with the worksheet of a module.
    fn with_sheet<T>(&self, macros: &Rc<Macros>, module: &str, work: impl FnOnce(&Worksheet) -> T) -> Option<T> {
        self.session_of(macros)?.read_workbook(|workbook| {
            let is_own = |sheet: &&Worksheet| sheet.code_name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(module));
            workbook.sheets().find(is_own).map(work)
        })
    }
}

impl EditorHost for Projects {
    fn title(&self) -> String {
        self.0.upgrade().map(|home| home.title()).unwrap_or_default()
    }

    fn documents(&self) -> Vec<EditorDocument> {
        let Some(home) = self.0.upgrade() else { return Vec::new() };
        home.make_projects();
        home.documents().0.into_iter().map(|(title, macros)| EditorDocument { title, macros }).collect()
    }

    fn current(&self) -> usize {
        self.0.upgrade().map_or(0, |home| home.documents().1)
    }

    fn icon(&self) -> &'static str {
        "Worksheet"
    }

    fn icon_of(&self, macros: &Rc<Macros>, module: &str) -> &'static str {
        self.with_sheet(macros, module, |_| "Worksheet").unwrap_or("Workbook")
    }

    fn caption_of(&self, macros: &Rc<Macros>, module: &str) -> Option<String> {
        self.with_sheet(macros, module, |sheet| sheet.name.to_string())
    }

    fn properties_of(&self, macros: &Rc<Macros>, module: &str) -> Vec<EditorProperty> {
        let of_sheet = self.with_sheet(macros, module, |sheet| {
            let states = STATES.map(|(name, _)| name);
            let state = STATES.iter().position(|(_, own)| *own == sheet.visibility).unwrap_or(0);
            vec![EditorProperty::new("Name", &*sheet.name), EditorProperty::with_choices("Visible", states[state], &states)]
        });
        if let Some(list) = of_sheet {
            return list;
        }
        let has_module = macros
            .project()
            .as_ref()
            .is_some_and(|project| project.module(module).is_some_and(|module| module.base().as_deref() == Some(WORKBOOK_BASE)));
        let Some(session) = self.session_of(macros).filter(|_| has_module) else { return Vec::new() };
        let (is_modified, is_1904) =
            session.read(|document| (document.is_modified(), document.workbook().dates == DateSystem::Date1904));
        let folder = session.path().and_then(|path| path.parent().map(|own| own.display().to_string())).unwrap_or_default();
        vec![
            read_only("Date1904", YES_OR_NO[usize::from(!is_1904)]),
            read_only("Name", session.title()),
            read_only("Path", folder),
            read_only("Saved", YES_OR_NO[usize::from(is_modified)]),
        ]
    }

    fn set_property(&self, macros: &Rc<Macros>, module: &str, name: &str, value: &str) -> Result<(), String> {
        let (Some(session), Some(sheet)) = (self.session_of(macros), self.with_sheet(macros, module, |sheet| sheet.id)) else {
            return Ok(());
        };
        let value = value.trim();
        match name {
            "Name" => session
                .try_edit("Rename Sheet", None, |workbook| Ok(workbook.rename_sheet(sheet, value)?))
                .map_err(|error| error.to_string()),
            "Visible" => {
                let state = STATES.iter().find(|(name, _)| name.starts_with(value) && !value.is_empty()).map(|(_, state)| *state);
                let state = state.ok_or_else(|| "Invalid property value".to_owned())?;
                session
                    .try_edit("Hide Sheet", None, |workbook| workbook.set_visibility(sheet, state))
                    .map_err(|error| error.to_string())
            }
            _ => Err("Invalid property value".to_owned()),
        }
    }

    fn has_object(&self, macros: &Rc<Macros>, module: &str) -> bool {
        self.with_sheet(macros, module, |sheet| sheet.visibility == Visibility::Visible).unwrap_or(false)
    }

    fn show_object(&self, macros: &Rc<Macros>, module: &str) {
        let sheet = self.with_sheet(macros, module, |sheet| sheet.id);
        let (Some(home), Some(session), Some(sheet)) = (self.0.upgrade(), self.session_of(macros), sheet) else { return };
        home.show(&session);
        session.activate(sheet);
        self.show_application();
    }

    fn module_renamed(&self, macros: &Rc<Macros>, old: &str, new: &str) {
        let Some(home) = self.0.upgrade() else { return };
        let book = home.books.borrow().iter().find(|book| Rc::ptr_eq(&book.macros, macros)).cloned();
        if let Some(book) = book {
            let book: Rc<dyn Book> = book;
            home.excel.module_renamed(&book, old, new);
        }
    }

    fn can_change(&self, macros: &Rc<Macros>) -> bool {
        let Some(home) = self.0.upgrade() else { return false };
        let books = home.books.borrow();
        // The file keeps macros that cannot be read, and so none can be added to it.
        books.iter().any(|book| Rc::ptr_eq(&book.macros, macros) && book.problem.borrow().is_none())
    }

    fn save(&self, macros: &Rc<Macros>) {
        let (Some(home), Some(session)) = (self.0.upgrade(), self.session_of(macros)) else { return };
        home.show(&session);
        if let Some(editor) = home.editor().filter(|editor| editor.shows(&session)) {
            editor.save_and(false, |_, _| {});
        }
    }

    fn show_application(&self) {
        let Some(editor) = self.0.upgrade().and_then(|home| home.editor()) else { return };
        if let Some(window) = TopLevel::get_top_level(Some(&editor)).and_then(|top| top.cast::<Window>()) {
            window.activate();
        }
        editor.focus_cells();
    }
}

impl SpreadsheetMacros {
    /// The place for the editor of this application.
    pub(super) fn place_for_editor(&self) -> &Rc<EditorOnDemand> {
        self.visual_basic.get_or_init(|| EditorOnDemand::new(&self.runner, Rc::new(Projects(self.own.clone()))))
    }

    /// Lets every open workbook have a project, as the editor shows it. That changes no file.
    fn make_projects(&self) {
        let books = self.books.borrow().clone();
        for book in books.iter().filter(|book| book.problem.borrow().is_none()) {
            let had_any = book.macros.project().is_some();
            let as_book: Rc<dyn Book> = book.clone();
            self.excel.follow_sheets(&as_book, true);
            if !had_any {
                book.saved_as_it_is();
            }
        }
    }

    /// The editor for Visual Basic, which is made when it is asked for first.
    pub fn visual_basic(&self) -> Rc<VisualBasicEditor> {
        self.place_for_editor().editor().clone()
    }

    /// Opens the editor for Visual Basic.
    pub fn show_visual_basic(&self) -> bool {
        self.visual_basic().show();
        true
    }

    /// Opens the code of a worksheet, or that of the workbook.
    pub fn show_code(&self, sheet: Option<SheetId>) -> bool {
        let Some(book) = self.active_book() else { return false };
        let editor = self.visual_basic();
        editor.refresh();
        let module = match sheet {
            Some(sheet) => book.session.read_workbook(|workbook| workbook.sheet(sheet)?.code_name.as_deref().map(str::to_owned)),
            None => book.session.read_workbook(|workbook| workbook.code_name.as_deref().map(str::to_owned)),
        };
        module.is_some_and(|module| editor.show_module(&book.macros, &module))
    }
}
