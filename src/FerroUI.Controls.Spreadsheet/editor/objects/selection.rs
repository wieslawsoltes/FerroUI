//! The pane with the names of all pictures, shapes and charts, from the front to the back.

use super::pane::{flat_button, frame};
use crate::commands::EditorCommand;
use crate::editor::SpreadsheetEditor;
use crate::forms::button;
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::TextTrimming;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Control, Dock, DockPanel, ListBox, ListBoxItem, SelectionMode, StackPanel, TextBox};
use ferroui_controls_office::format::label;
use ferroui_spreadsheet_core::drawing::Drawing;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A drawing in the list.
#[derive(Clone, PartialEq)]
struct Row {
    id: u32,
    name: Arc<str>,
    is_hidden: bool,
}

impl Row {
    fn of(drawing: &Drawing) -> Self {
        let name = if drawing.name.is_empty() { format!("Object {}", drawing.id).into() } else { drawing.name.clone() };
        Self { id: drawing.id, name, is_hidden: drawing.is_hidden }
    }
}

pub(crate) struct SelectionPane {
    editor: WeakRef<SpreadsheetEditor>,
    control: Ref<Control>,
    list: Ref<ListBox>,
    rows: RefCell<Vec<Row>>,
    /// The list follows the worksheet, so its selection is not the user's.
    is_updating: Cell<bool>,
}

impl SelectionPane {
    pub fn new(editor: &SpreadsheetEditor) -> Rc<Self> {
        let weak = editor.to_ref().downgrade();
        let tools = StackPanel::new();
        tools.set_orientation(Orientation::Horizontal);
        tools.set_spacing(6.0);
        for (text, is_hidden) in [("Show All", false), ("Hide All", true)] {
            let weak = weak.clone();
            tools.children().add(button(text, move || {
                if let Some(editor) = weak.upgrade() {
                    editor.hide_drawings(None, is_hidden);
                }
            }));
        }
        for command in [EditorCommand::BringForward, EditorCommand::SendBackward] {
            let weak = weak.clone();
            tools.children().add(flat_button(command.icon().unwrap_or_default(), command.label(), move || {
                if let Some(editor) = weak.upgrade() {
                    editor.execute(command);
                }
            }));
        }
        let list = ListBox::new();
        list.set_selection_mode(SelectionMode::MULTIPLE);
        let close = |editor: &SpreadsheetEditor| editor.set_shows_selection_pane(false);
        let control = frame("Selection", &weak, close, Some(tools.upcast()), list.clone().upcast());
        let this = Rc::new(Self { editor: weak, control, list, rows: RefCell::default(), is_updating: Cell::new(false) });
        let own = Rc::downgrade(&this);
        this.list.selection_changed(move |_, _| {
            if let Some(this) = own.upgrade().filter(|this| !this.is_updating.get()) {
                this.take_selection();
            }
        });
        this
    }

    pub const fn control(&self) -> &Ref<Control> {
        &self.control
    }

    #[cfg(test)]
    pub fn list(&self) -> &Ref<ListBox> {
        &self.list
    }

    fn take_selection(&self) {
        let Some(editor) = self.editor.upgrade() else { return };
        let chosen = self.list.selection().selected_indexes();
        let ids: Vec<u32> = {
            let rows = self.rows.borrow();
            chosen.iter().filter_map(|index| rows.get(usize::try_from(index).ok()?)).map(|row| row.id).collect()
        };
        editor.grid().select_drawings(&ids);
    }

    /// Shows the drawings of the worksheet as they are now.
    pub fn update(self: &Rc<Self>) {
        let Some(editor) = self.editor.upgrade() else { return };
        let rows = editor
            .session()
            .and_then(|session| session.read_sheet(|_, sheet| sheet.drawings.iter().rev().map(Row::of).collect::<Vec<_>>()))
            .unwrap_or_default();
        self.is_updating.set(true);
        if *self.rows.borrow() != rows {
            let items = self.list.items();
            items.clear();
            for row in &rows {
                items.add(Some(Rc::new(self.make_row(row))));
            }
            *self.rows.borrow_mut() = rows;
        }
        let selected = editor.grid().selected_drawings();
        let wanted: Vec<i32> =
            (0i32..).zip(&*self.rows.borrow()).filter(|(_, row)| selected.contains(&row.id)).map(|(at, _)| at).collect();
        let selection = self.list.selection();
        let mut known: Vec<i32> = selection.selected_indexes().iter().collect();
        known.sort_unstable();
        if known != wanted {
            selection.clear();
            wanted.iter().for_each(|index| selection.select(*index));
        }
        self.is_updating.set(false);
    }

    fn make_row(self: &Rc<Self>, row: &Row) -> Ref<ListBoxItem> {
        let item = ListBoxItem::new();
        item.set_padding(Thickness::symmetric(6.0, 1.0));
        item.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        let panel = DockPanel::new();
        let (id, is_hidden, weak) = (row.id, row.is_hidden, self.editor.clone());
        let eye =
            flat_button(if is_hidden { "HideShape" } else { "ShowSheet" }, if is_hidden { "Show" } else { "Hide" }, move || {
                if let Some(editor) = weak.upgrade() {
                    editor.hide_drawings(Some(id), !is_hidden);
                }
            });
        DockPanel::set_dock(&eye, Dock::Right);
        panel.children().add(eye);
        let name = label(&row.name);
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        name.set_opacity(if is_hidden { 0.5 } else { 1.0 });
        panel.children().add(name.clone());
        // A double click on the name begins to change it.
        let (own, old, weak) = (Rc::downgrade(self), row.name.clone(), panel.downgrade());
        name.add_handler(InputElement::double_tapped_event(), move |_, e| {
            if let (Some(this), Some(panel)) = (own.upgrade(), weak.upgrade()) {
                e.set_handled(true);
                this.rename(&panel, id, &old);
            }
        });
        item.set_content(Some(Rc::new(panel)));
        item
    }

    /// Puts a box for another name into the place of the name.
    fn rename(self: &Rc<Self>, panel: &DockPanel, id: u32, old: &Arc<str>) {
        let children = panel.children();
        let Some(name) = children.to_vec().last().cloned() else { return };
        children.remove(&name);
        let input = TextBox::new();
        input.set_text(Some(old));
        children.add(input.clone());
        let weak = self.editor.clone();
        let finish = {
            let (input, old, this) = (input.downgrade(), Arc::clone(old), Rc::downgrade(self));
            move |is_taken: bool| {
                let (Some(input), Some(editor), Some(this)) = (input.upgrade(), weak.upgrade(), this.upgrade()) else { return };
                let text = input.text().map(|text| text.trim().to_owned()).unwrap_or_default();
                // The list is made again, with the new name or with the old one.
                this.rows.borrow_mut().clear();
                if is_taken && !text.is_empty() && text != *old {
                    editor.rename_drawing(id, &text);
                }
                editor.post_status();
            }
        };
        let finish = Rc::new(finish);
        let by_key = Rc::clone(&finish);
        input.key_down(move |_, e| match e.key {
            Key::Enter | Key::Escape => {
                e.set_handled(true);
                by_key(e.key == Key::Enter);
            }
            _ => {}
        });
        input.lost_focus(move |_, _| finish(true));
        input.focus();
        input.select_all();
    }
}

impl SpreadsheetEditor {
    /// Hides or shows one of the drawings or all of them.
    pub(super) fn hide_drawings(&self, id: Option<u32>, is_hidden: bool) {
        let ids: Option<Vec<u32>> = match id {
            Some(id) => Some(vec![id]),
            None => self
                .session()
                .and_then(|session| session.read_sheet(|_, sheet| sheet.drawings.iter().map(|drawing| drawing.id).collect())),
        };
        let Some(ids) = ids.filter(|ids| !ids.is_empty() && !self.is_read_only()) else { return };
        let name = if is_hidden { "Hide Object" } else { "Show Object" };
        self.edit(name, false, |workbook, sheet, _| {
            workbook.change_drawings(sheet, &ids, |drawing| drawing.is_hidden = is_hidden)
        });
    }

    pub(super) fn rename_drawing(&self, id: u32, name: &str) {
        if self.is_read_only() {
            return;
        }
        self.edit("Rename Object", false, |workbook, sheet, _| {
            workbook.change_drawings(sheet, &[id], |drawing| drawing.name = name.into())
        });
    }
}
