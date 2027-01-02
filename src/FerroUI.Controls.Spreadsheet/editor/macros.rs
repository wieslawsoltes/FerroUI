//! What the editor does for the macros of its workbooks.

use super::menus::Entry;
use super::SpreadsheetEditor;
use crate::charts::object_of;
use crate::commands::EditorCommand;
use crate::grid::GridMenu;
use crate::macros::{Closed, SpreadsheetMacros};
use ferroui_base::input::KeyEventArgs;
use ferroui_base::IntoRef;
use ferroui_controls::{Control, Panel};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_host::CommandBar;
use std::rc::Rc;
use std::sync::Arc;

impl SpreadsheetEditor {
    /// The macros of the open workbooks, where [`Self::enable_macros`] was called.
    pub fn macros(&self) -> Option<Rc<SpreadsheetMacros>> {
        self.macros.borrow().clone()
    }

    pub(crate) fn set_macros(&self, macros: &Rc<SpreadsheetMacros>) {
        if let Some(before) = self.macros.replace(Some(macros.clone())) {
            before.runner().stop();
            remove(before.desk().clone());
            remove(before.bar().control().clone());
        }
        self.above.children().insert(0, macros.bar().control().clone());
        let weak = Rc::downgrade(macros);
        self.grid.set_edit_gate(move |cell, then| match weak.upgrade() {
            Some(macros) => macros.ask_to_edit(cell, then),
            None => then(),
        });
        self.place_desk();
    }

    /// Puts the windows of macros above everything else of the template.
    pub(super) fn place_desk(&self) {
        let Some(macros) = self.macros() else { return };
        remove(macros.desk().clone());
        let parts = self.parts.borrow();
        let root = parts.dialog_host.as_ref().and_then(|host| host.parent()).and_then(|parent| parent.cast::<Panel>());
        if let Some(root) = root {
            root.children().add(macros.desk().clone());
        }
    }

    /// Runs the macro that a key has while cells are selected.
    pub(super) fn take_key_of_macro(&self, e: &KeyEventArgs) {
        if self.has_dialog() || self.grid.edit_mode().is_some() || !self.has_cells_focus() {
            return;
        }
        if self.macros().is_some_and(|macros| macros.take_key(e)) {
            e.set_handled(true);
        }
    }

    /// Runs one of the commands for macros.
    pub(super) fn run_for_macros(&self, command: EditorCommand) -> bool {
        let Some(macros) = self.macros() else { return false };
        match command {
            #[cfg(feature = "visual-basic-editor")]
            EditorCommand::VisualBasic => macros.show_visual_basic(),
            #[cfg(feature = "visual-basic-editor")]
            EditorCommand::ViewCode => macros.show_code(self.session().map(|session| session.active_sheet())),
            EditorCommand::ShowMacros => macros.show_list(),
            EditorCommand::EnableMacros => macros.enable_content(),
            EditorCommand::MacroSecurity => {
                macros.show_security();
                true
            }
            EditorCommand::AssignMacro => self.assign_macro(&macros),
            EditorCommand::RecordMacro => macros.show_record_macro(),
            EditorCommand::StopRecording => macros.stop_recording().is_some(),
            EditorCommand::UseRelativeReferences => {
                macros.set_relative_references(!macros.uses_relative_references());
                true
            }
            _ => false,
        }
    }

    /// Chooses the macro of the selected drawing.
    fn assign_macro(&self, macros: &SpreadsheetMacros) -> bool {
        let (Some(session), Some(id)) = (self.session(), self.grid().selected_drawings().first().copied()) else { return false };
        let sheet = session.active_sheet();
        let known = session.read_sheet(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
            Some(match &drawing.content {
                DrawingContent::Control(control) => control.macro_name.to_string(),
                _ => object_of(drawing)?.macro_name().unwrap_or_default().to_owned(),
            })
        });
        let Some(known) = known.flatten() else { return false };
        macros.choose(&known, move |name| {
            // The file has the name with the mark of its own workbook.
            let name = if name.is_empty() || name.contains('!') { name.to_owned() } else { format!("[0]!{name}") };
            session.edit("Assign Macro", None, |workbook| {
                let is_control = workbook.sheet(sheet).is_some_and(|sheet| {
                    sheet.drawings.iter().any(|own| own.id == id && matches!(own.content, DrawingContent::Control(_)))
                });
                if is_control {
                    return workbook.change_controls(sheet, &[id], |control| control.macro_name = name.as_str().into());
                }
                workbook.change_drawings(sheet, &[id], |drawing| {
                    if let Some(object) = object_of(drawing) {
                        drawing.content = DrawingContent::Other(Arc::new(object.with_macro(&name)));
                    }
                })
            });
        })
    }

    /// Does something once when no question is open any more. It gets whether the last one was
    /// accepted.
    pub(crate) fn when_closed(&self, closed: Closed) {
        *self.closed.borrow_mut() = Some(closed);
    }

    /// Takes back what waits for the end of the questions. Says whether something did.
    pub(crate) fn forget_closed(&self) -> bool {
        self.closed.take().is_some()
    }

    /// The last question is closed.
    pub(super) fn dialogs_closed(&self, is_accepted: bool) {
        let closed = self.closed.take();
        if let Some(closed) = closed {
            closed(is_accepted);
        }
    }

    /// The commands that macros added to a menu.
    pub(super) fn entries_of_macros(&self, menu: &str) -> Vec<Entry> {
        let Some(macros) = self.macros() else { return Vec::new() };
        let mut entries = Vec::new();
        if let Some(bar) = macros.excel().command_bars().bar(menu) {
            add_entries(&bar, &mut entries);
        }
        if !entries.is_empty() && !matches!(entries[0], Entry::Line) {
            entries.insert(0, Entry::Line);
        }
        entries
    }
}

fn remove(control: impl IntoRef<Control>) {
    let control = control.into_ref();
    if let Some(parent) = control.parent().and_then(|parent| parent.cast::<Panel>()) {
        parent.children().remove(&control);
    }
}

fn add_entries(bar: &CommandBar, entries: &mut Vec<Entry>) {
    for control in bar.commands() {
        if control.begins_group() {
            entries.push(Entry::Line);
        }
        let caption = control.caption().replace('&', "");
        if let Some(menu) = &control.menu {
            entries.push(Entry::Heading(caption));
            add_entries(menu, entries);
            continue;
        }
        if !control.is_enabled() {
            entries.push(Entry::Heading(caption));
            continue;
        }
        let run = control.clone();
        entries.push(Entry::other(caption, control.is_down(), move |editor: &SpreadsheetEditor| {
            editor.macros().is_some_and(|macros| macros.run(&run.macro_name()))
        }));
    }
}

/// The name that macros have for a menu.
pub(super) fn name_of_menu(menu: GridMenu) -> &'static str {
    match menu {
        GridMenu::Cells => "Cell",
        GridMenu::Columns => "Column",
        GridMenu::Rows => "Row",
        GridMenu::Drawings => "Shapes",
    }
}

impl SpreadsheetMacros {
    /// Asks whether a double click begins to edit a cell.
    fn ask_to_edit(&self, cell: CellRef, then: Box<dyn FnOnce()>) {
        self.ask_for_cells("BeforeDoubleClick", Some(vec![RangeRef::cell(cell)]), then);
    }

    /// Asks whether the menu of the cells opens.
    pub(super) fn ask_for_menu(&self, menu: GridMenu) {
        let Some(editor) = self.editor() else { return };
        self.ask_for_cells("BeforeRightClick", None, Box::new(move || editor.show_grid_menu(menu)));
    }

    /// Asks with cells, or with those that are selected.
    fn ask_for_cells(&self, event: &str, cells: Option<Vec<RangeRef>>, then: Box<dyn FnOnce()>) {
        let Some(session) = self.editor().and_then(|editor| editor.session()) else { return then() };
        let (sheet, cells) = (session.active_sheet(), cells.unwrap_or_else(|| session.selection()));
        let arguments = |this: &Self, book: &_| vec![this.excel().range_object(book, sheet, cells).into()];
        self.ask(Some(sheet), event, arguments, move |is_cancelled| {
            if !is_cancelled {
                then();
            }
        });
    }
}
