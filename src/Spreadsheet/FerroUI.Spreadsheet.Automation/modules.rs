//! The modules of a project that belong to the workbook and to its worksheets.

use crate::{Book, Excel};
use ferroui_spreadsheet_core::{SheetId, SheetKind, Worksheet};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject, CHART_BASE, SHEET_BASE, WORKBOOK_BASE};
use rustc_hash::FxHashMap;
use std::rc::Rc;
use std::sync::Arc;

/// The module of the workbook where a project does not say another one.
const USUAL: &str = "ThisWorkbook";

/// A worksheet as its module follows it.
#[derive(Clone, PartialEq)]
struct Tab {
    id: SheetId,
    name: Arc<str>,
    code_name: Option<Arc<str>>,
    is_chart: bool,
}

/// The modules of the worksheets of one workbook.
#[derive(Default)]
pub(crate) struct SheetModules {
    /// The names of the modules, also those of worksheets that are gone.
    names: FxHashMap<SheetId, Arc<str>>,
    /// The modules of worksheets that were deleted, which undo can bring back.
    lost: Vec<(SheetId, ProjectModule)>,
    /// The worksheets as they were followed last, and the number of the project then.
    followed: (u64, Vec<Tab>),
}

fn book_module(project: &VisualBasicProject) -> Option<&ProjectModule> {
    project.modules.iter().find(|module| module.base().as_deref() == Some(WORKBOOK_BASE))
}

/// The name that macros know the workbook by.
pub(crate) fn name_of_book(book: &dyn Book) -> String {
    let macros = book.macros();
    let project = macros.as_ref().map(|macros| macros.project());
    let module = project.as_ref().and_then(|project| project.as_ref()).and_then(book_module);
    module.map_or_else(|| USUAL.to_owned(), |module| module.name.clone())
}

impl SheetModules {
    /// Gives each worksheet its module. The result has the names that are new for worksheets.
    fn follow(&mut self, project: &mut VisualBasicProject, tabs: &[Tab]) -> Vec<(SheetId, Arc<str>)> {
        if book_module(project).is_none() {
            project.modules.insert(0, ProjectModule::document(USUAL, WORKBOOK_BASE, ""));
        }
        let gone: Vec<SheetId> = self.names.keys().copied().filter(|id| !tabs.iter().any(|tab| tab.id == *id)).collect();
        for id in gone {
            let at = project.modules.iter().position(|module| module.name.eq_ignore_ascii_case(&self.names[&id]));
            if let Some(at) = at {
                self.lost.push((id, project.modules.remove(at)));
            }
        }
        let mut new = Vec::new();
        for tab in tabs {
            let base = if tab.is_chart { CHART_BASE } else { SHEET_BASE };
            if let Some(at) = self.lost.iter().position(|(id, _)| *id == tab.id) {
                let (_, module) = self.lost.remove(at);
                if project.module(&module.name).is_none() {
                    project.insert_document(module);
                }
            }
            // A project that another program made can know a worksheet by what its tab says.
            let is_document = |name: &str| project.module(name).is_some_and(|module| module.base().as_deref() == Some(base));
            let of_tab = || Some(tab.name.clone()).filter(|name| tab.code_name.is_none() && is_document(name));
            let known = self.names.get(&tab.id).or(tab.code_name.as_ref()).cloned().or_else(of_tab);
            let name = known.unwrap_or_else(|| project.free_name(if tab.is_chart { "Chart" } else { "Sheet" }).into());
            project.add_document(&name, base);
            if tab.code_name.as_deref() != Some(&*name) {
                new.push((tab.id, name.clone()));
            }
            self.names.insert(tab.id, name);
        }
        new
    }
}

impl Excel {
    /// The user gave a module another name. Where it belongs to a worksheet or to the workbook, that
    /// has the name as well.
    pub fn module_renamed(&self, book: &Rc<dyn Book>, old: &str, new: &str) {
        let state = self.state_of(book.id());
        let mut renamed: Vec<(SheetId, Arc<str>)> = Vec::new();
        for (id, name) in &mut state.modules.borrow_mut().names {
            if name.eq_ignore_ascii_case(old) {
                *name = new.into();
                renamed.push((*id, name.clone()));
            }
        }
        let workbook = name_of_book(&**book);
        if !renamed.is_empty() || workbook.eq_ignore_ascii_case(new) {
            book.with(&mut |document| document.set_code_names(&workbook, &renamed));
        }
    }

    /// Gives the worksheets of a workbook their modules in its project, and takes those of deleted
    /// ones out. `makes_project` makes one where the workbook has none yet. What runs goes on. Says
    /// whether the project is another one now.
    pub fn follow_sheets(&self, book: &Rc<dyn Book>, makes_project: bool) -> bool {
        let Some(macros) = book.macros() else { return false };
        if macros.project().is_none() {
            if !makes_project {
                return false;
            }
            let mut project = VisualBasicProject::new("VBAProject");
            project.add_references("Excel");
            macros.set_project(Some(project));
        }
        let mut tabs = Vec::new();
        book.with(&mut |document| {
            let tab = |sheet: &Worksheet| Tab {
                id: sheet.id,
                name: sheet.name.clone(),
                code_name: sheet.code_name.clone().filter(|name| !name.is_empty()),
                is_chart: sheet.kind == SheetKind::Chart,
            };
            tabs = document.workbook().sheets().filter(|sheet| sheet.kind != SheetKind::Other).map(tab).collect();
        });
        let state = self.state_of(book.id());
        let mut modules = state.modules.borrow_mut();
        if modules.followed.0 == macros.revision() && modules.followed.1 == tabs {
            return false;
        }
        // Most changes need no other modules, and so the file keeps its project as it is.
        let count = |project: &VisualBasicProject| {
            let names = project.modules.iter().map(|module| module.name.to_lowercase());
            names.collect::<std::collections::BTreeSet<_>>()
        };
        let Some(mut project) = macros.project().clone() else { return false };
        let before = count(&project);
        let names = modules.follow(&mut project, &tabs);
        let is_changed = count(&project) != before;
        if is_changed {
            macros.change_settings(|own| *own = project);
        }
        if !names.is_empty() {
            let workbook = name_of_book(&**book);
            book.with(&mut |document| document.set_code_names(&workbook, &names));
            for (id, name) in names {
                if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.code_name = Some(name);
                }
            }
        }
        modules.followed = (macros.revision(), tabs);
        is_changed
    }
}
