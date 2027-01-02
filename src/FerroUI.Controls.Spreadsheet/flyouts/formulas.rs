//! The menus with functions and names.

use super::EditorFlyout as F;
use crate::editor::menus::Entry;
use crate::editor::SpreadsheetEditor;
use crate::grid::CellEditMode;
use ferroui_spreadsheet_core::calc::{function_help, help_of, FunctionHelp};
use std::rc::Rc;

/// The functions that the menu of the last ones starts with.
const USUAL: [&str; 10] = ["SUM", "AVERAGE", "IF", "HYPERLINK", "COUNT", "MAX", "SIN", "SUMIF", "PMT", "STDEV"];

/// How many of the last functions are kept.
const LAST: usize = 10;

fn entry(help: &'static FunctionHelp) -> Entry {
    Entry::Other(help.name.to_owned(), false, Rc::new(move |editor: &SpreadsheetEditor| editor.ask_function(help)))
}

fn insert() -> Entry {
    crate::commands::EditorCommand::InsertFunction.into()
}

fn of_category(category: &str) -> Vec<Entry> {
    let mut all: Vec<_> = function_help().iter().filter(|help| help.category == category).collect();
    all.sort_by_key(|help| help.name);
    all.into_iter().map(entry).collect()
}

/// The menu of a category, or of several ones.
pub(super) fn menu(editor: &SpreadsheetEditor, flyout: F) -> Option<Vec<Entry>> {
    const MORE: [&str; 6] = ["Statistical", "Engineering", "Information", "Database", "Compatibility", "Web"];
    let mut entries = match flyout {
        F::RecentFunctions => {
            let last = editor.last_functions();
            let usual = USUAL.iter().copied().filter(|name| !last.contains(name));
            last.iter().copied().chain(usual).take(LAST).filter_map(help_of).map(entry).collect()
        }
        F::FinancialFunctions => of_category("Financial"),
        F::LogicalFunctions => of_category("Logical"),
        F::TextFunctions => of_category("Text"),
        F::DateFunctions => of_category("Date & Time"),
        F::LookupFunctions => of_category("Lookup & Reference"),
        F::MathFunctions => of_category("Math & Trig"),
        F::MoreFunctions => return Some(MORE.iter().map(|name| Entry::Menu(name, of_category(name))).collect()),
        _ => return None,
    };
    entries.extend([Entry::Line, insert()]);
    Some(entries)
}

/// The names of the workbook, each of which goes into the formula.
pub(super) fn names(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let Some(session) = editor.session() else { return Vec::new() };
    let sheet = session.active_sheet();
    let mut names: Vec<String> = session.read_workbook(|workbook| {
        let is_seen = |name: &&ferroui_spreadsheet_core::workbook::DefinedName| {
            !name.is_hidden && !name.is_built_in() && name.sheet.is_none_or(|own| own == sheet)
        };
        let tables = workbook.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| table.name.to_string());
        workbook.names.iter().filter(is_seen).map(|name| name.name.to_string()).chain(tables).collect()
    });
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    let entry = |name: String| {
        let text = name.clone();
        Entry::Other(name, false, Rc::new(move |editor: &SpreadsheetEditor| editor.write_into_formula(&text)))
    };
    names.into_iter().map(entry).collect()
}

impl SpreadsheetEditor {
    /// Asks for the arguments of a function. A formula that is typed gets it at its end.
    pub(super) fn ask_function(&self, help: &'static FunctionHelp) {
        let typed = self.grid().edit_text();
        if typed.is_some() {
            self.grid().cancel_edit();
        }
        self.show_arguments(help, typed.as_deref());
    }

    /// Writes a text at the end of the formula that is typed, or begins one with it.
    fn write_into_formula(&self, text: &str) {
        let typed = self.grid().edit_text().filter(|typed| typed.starts_with('='));
        if typed.is_some() {
            self.grid().cancel_edit();
        }
        let text = format!("{}{text}", typed.as_deref().unwrap_or("="));
        self.focus_cells();
        self.grid().begin_edit(CellEditMode::Enter, Some(&text));
    }
}
