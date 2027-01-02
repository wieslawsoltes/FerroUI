//! What helps while a cell is typed into: the functions and names that begin with the typed letters,
//! the arguments of the function around the caret, the items of a list, and the notes of cells.

use super::editing::CellEditMode;
use super::{GridRequest, SpreadsheetGrid};
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers, PointerReleasedEventArgs};
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{BoxedValue, Point, Rect, Ref, Thickness};
use ferroui_controls::documents::{Inline, Run};
use ferroui_controls::primitives::{Popup, ScrollBarVisibility};
use ferroui_controls::{
    Control, FlyoutPresenter, ListBox, ListBoxItem, PlacementMode, ScrollViewer, StackPanel, TextBlock, ToolTip,
};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::calc::{function_help, help_of};
use ferroui_spreadsheet_core::control::ControlInput;
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::formula::tokens::{call_at, tokens, TokenKind};
use ferroui_spreadsheet_core::pivot::PivotButton;
use ferroui_spreadsheet_rendering::{Hit, PaintedControl};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// How many suggestions are shown.
const MOST: usize = 60;
/// How many items of a list are shown.
const MOST_ITEMS: usize = 2000;

/// The height of the list, and of an item where the list says how many it shows.
const LIST: f64 = 260.0;
const LIST_ROW: f64 = 22.0;

/// What the open list is for.
#[derive(Clone, Debug, PartialEq)]
enum ListKind {
    /// It replaces a part of the typed text, in bytes.
    Complete(Range<usize>),
    /// It is the value of the cell.
    Value(CellRef),
    /// It is chosen in a drop-down above the cells, by its number.
    Control(u32),
}

/// The popups of the grid. Each one is made when it is needed first.
#[derive(Default)]
pub(super) struct Assist {
    list: Option<(Ref<Popup>, Ref<ListBox>)>,
    kind: Option<ListKind>,
    items: Vec<String>,
    hint: Option<(Ref<Popup>, Ref<TextBlock>)>,
    note: Option<(Ref<Popup>, Ref<TextBlock>)>,
    /// The cell whose note is shown, or that the pointer is over.
    noted: Option<CellRef>,
    /// Counts the cells the pointer goes over, so that only the last one shows its note.
    hovered: Rc<Cell<u64>>,
    /// The drop-down whose list the last press closed.
    closed: Option<u32>,
}

pub(crate) fn popup_with(owner: &SpreadsheetGrid, child: impl Into<Ref<Control>>) -> Ref<Popup> {
    let popup = Popup::new();
    popup.set_child(child.into());
    let owner: Ref<Control> = owner.to_ref().upcast();
    popup.set_placement_target(owner.clone());
    popup.set_popup_parent(Some(&owner));
    popup.set_is_light_dismiss_enabled(false);
    popup
}

pub(crate) fn presenter(content: BoxedValue) -> Ref<FlyoutPresenter> {
    let presenter = FlyoutPresenter::new();
    presenter.set_content(Some(content));
    presenter.set_padding(Thickness::uniform(2.0));
    presenter.set_min_height(0.0);
    presenter.set_min_width(0.0);
    presenter.set_focusable(false);
    presenter
}

impl SpreadsheetGrid {
    pub(super) fn close_assist(&self) {
        self.close_list();
        self.close_note();
        let hint = self.assist.borrow().hint.as_ref().map(|(popup, _)| popup.clone());
        if let Some(hint) = hint {
            hint.set_is_open(false);
        }
    }

    fn close_list(&self) {
        let (kind, list) = {
            let mut assist = self.assist.borrow_mut();
            (assist.kind.take(), assist.list.as_ref().map(|(popup, _)| popup.clone()))
        };
        if let Some(list) = list {
            list.set_is_open(false);
        }
        if let Some(ListKind::Control(id)) = kind {
            self.set_control_open(id, false);
        }
    }

    /// A press closes the list of a drop-down, also one on the drop-down itself.
    pub(super) fn close_control_list(&self) {
        let open = match self.assist.borrow().kind {
            Some(ListKind::Control(id)) => Some(id),
            _ => None,
        };
        if open.is_some() {
            self.close_list();
        }
        self.assist.borrow_mut().closed = open;
    }

    /// Whether a list of suggestions or values is open.
    pub fn is_list_open(&self) -> bool {
        self.assist.borrow().kind.is_some()
    }

    /// The suggestions or values of the open list, and the chosen one.
    pub fn list_items(&self) -> (Vec<String>, Option<usize>) {
        let assist = self.assist.borrow();
        let chosen = assist.list.as_ref().and_then(|(_, list)| usize::try_from(list.selected_index()).ok());
        (assist.items.clone(), chosen)
    }

    fn list(&self) -> (Ref<Popup>, Ref<ListBox>) {
        if let Some(known) = self.assist.borrow().list.clone() {
            return known;
        }
        let list = ListBox::new();
        list.set_focusable(false);
        ScrollViewer::set_horizontal_scroll_bar_visibility_on(&list, ScrollBarVisibility::Disabled);
        let weak = self.to_ref().downgrade();
        list.pointer_released(move |_, _: &PointerReleasedEventArgs| {
            // The selection follows the pointer before it goes up.
            if let Some(this) = weak.upgrade() {
                this.accept_item();
            }
        });
        let popup = popup_with(self, presenter(Rc::new(list.clone().upcast::<Control>())).upcast::<Control>());
        popup.set_placement(PlacementMode::BottomEdgeAlignedLeft);
        self.assist.borrow_mut().list = Some((popup.clone(), list.clone()));
        (popup, list)
    }

    fn show_list(&self, kind: ListKind, items: Vec<(String, &'static str)>, chosen: usize, place: Rect) {
        let (popup, list) = self.list();
        let texts: Vec<String> = items.iter().map(|(text, _)| text.clone()).collect();
        let is_same = {
            let mut assist = self.assist.borrow_mut();
            assist.kind = Some(kind);
            std::mem::replace(&mut assist.items, texts.clone()) == texts && !texts.is_empty()
        };
        let rows = list.items();
        if !is_same || rows.view().count() != items.len() {
            rows.clear();
            for (text, description) in &items {
                let item = ListBoxItem::new();
                item.set_focusable(false);
                item.set_padding(Thickness::symmetric(8.0, 3.0));
                item.set_min_height(0.0);
                let label = TextBlock::new();
                label.set_text(Some(text));
                if description.is_empty() {
                    item.set_content(Some(Rc::new(label.upcast::<Control>())));
                } else {
                    let row = StackPanel::new();
                    row.set_orientation(Orientation::Horizontal);
                    row.set_spacing(12.0);
                    label.set_min_width(110.0);
                    let about = TextBlock::new();
                    about.set_text(Some(description));
                    about.set_opacity(0.65);
                    about.set_font_size(11.0);
                    about.set_max_width(360.0);
                    about.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
                    about.set_vertical_alignment(VerticalAlignment::Center);
                    row.children().add(label);
                    row.children().add(about);
                    item.set_content(Some(Rc::new(row.upcast::<Control>())));
                }
                rows.add(Some(Rc::new(item.upcast::<Control>())));
            }
        }
        list.set_max_height(LIST);
        list.set_selected_index(i32::try_from(chosen).unwrap_or(0));
        popup.set_placement_rect(Some(place));
        popup.set_is_open(true);
        list.scroll_into_view(list.selected_index());
    }

    fn move_choice(&self, by: i32) {
        let Some((_, list)) = self.assist.borrow().list.clone() else {
            return;
        };
        let count = i32::try_from(self.assist.borrow().items.len()).unwrap_or(0);
        if count > 0 {
            list.set_selected_index((list.selected_index() + by).clamp(0, count - 1));
            list.scroll_into_view(list.selected_index());
        }
    }

    /// Takes the chosen item of the list. Says whether there was one.
    fn accept_item(&self) -> bool {
        let (kind, chosen, item) = {
            let assist = self.assist.borrow();
            let chosen = assist.list.as_ref().and_then(|(_, list)| usize::try_from(list.selected_index()).ok());
            (assist.kind.clone(), chosen, chosen.and_then(|chosen| assist.items.get(chosen).cloned()))
        };
        let (Some(kind), Some(item)) = (kind, item) else {
            return false;
        };
        self.close_list();
        match kind {
            ListKind::Complete(range) => {
                let is_function = help_of(&item).is_some();
                self.replace_typed(range, &if is_function { format!("{item}(") } else { item });
            }
            ListKind::Control(id) => {
                let item = chosen.and_then(|chosen| u32::try_from(chosen).ok());
                self.use_control(id, ControlInput::Items(item.into_iter().collect()));
            }
            ListKind::Value(cell) => {
                if let Some(session) = self.session() {
                    let sheet = session.active_sheet();
                    let now = crate::session::now();
                    session.edit(format!("Typing \"{item}\" in {cell}"), Some(cell.row..=cell.row), |workbook| {
                        workbook.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text: &item, now })
                    });
                }
            }
        }
        true
    }

    /// Takes the keys of an open list. Says whether it had one for this key.
    pub(super) fn assist_key(&self, e: &KeyEventArgs) -> bool {
        let kind = self.assist.borrow().kind.clone();
        let Some(kind) = kind else { return false };
        match e.key {
            Key::Up => self.move_choice(-1),
            Key::Down => self.move_choice(1),
            Key::PageUp => self.move_choice(-10),
            Key::PageDown => self.move_choice(10),
            Key::Tab if e.key_modifiers.is_empty() => return self.accept_item(),
            Key::Enter if !matches!(kind, ListKind::Complete(_)) => return self.accept_item(),
            Key::Escape => self.close_list(),
            Key::LeftShift | Key::RightShift | Key::LeftCtrl | Key::RightCtrl | Key::LeftAlt | Key::RightAlt => return false,
            _ => {
                if !matches!(kind, ListKind::Complete(_)) {
                    self.close_list();
                    // Alt+Up closes it as Alt+Down opened it.
                    return e.key_modifiers == KeyModifiers::ALT && e.key == Key::Up;
                }
                return false;
            }
        }
        true
    }

    /// Opens the list of a drop-down above the cells.
    pub(super) fn open_control_list(&self, id: u32, painted: &PaintedControl) {
        if self.assist.borrow_mut().closed.take() == Some(id) || painted.value.items.is_empty() {
            return;
        }
        let Some(place) = self.bounds_of_drawing(id) else { return };
        let items = painted.value.items.iter().take(MOST_ITEMS).map(|item| (item.to_string(), "")).collect();
        let chosen = painted.value.selected.first().map_or(0, |item| *item as usize);
        let (_, list) = self.list();
        list.set_min_width(place.width);
        self.show_list(ListKind::Control(id), items, chosen, place);
        list.set_max_height(f64::from(painted.control.lines) * LIST_ROW);
        if painted.value.selected.is_empty() {
            list.set_selected_index(-1);
        }
        self.set_control_open(id, true);
    }

    /// Opens the list of values for the active cell: those of its rule, or those of its column.
    pub fn open_list(&self) -> bool {
        let (Some(session), false) = (self.session(), self.is_read_only()) else {
            return false;
        };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        // The button of a filter is the list of its cell.
        let filter =
            self.read(|_, sheet| sheet.filters().any(|filter| filter.range.start.row == cell.row && filter.range.contains(cell)));
        let filter = filter.map(|is_filter| {
            is_filter || matches!(self.pivot_button(cell), Some(PivotButton::Filter { .. } | PivotButton::Page(_)))
        });
        let Some(place) = self.place_of(self.read(|_, sheet| sheet.merge_at(cell)).flatten().unwrap_or(RangeRef::cell(cell)))
        else {
            return false;
        };
        if filter == Some(true) {
            self.request(&GridRequest::Filter(cell, place));
            return true;
        }
        let environment = session.environment();
        let mut items = session.read_workbook(|workbook| workbook.list_items(sheet, cell, &environment));
        if items.is_empty() {
            items = session.read_workbook(|workbook| entries_near(workbook, sheet, cell));
        }
        items.truncate(MOST_ITEMS);
        if items.is_empty() {
            return false;
        }
        let shown = session.read_workbook(|workbook| workbook.shown_text(sheet, cell));
        let chosen = items.iter().position(|item| *item == shown).unwrap_or(0);
        let (_, list) = self.list();
        list.set_min_width(place.width);
        self.show_list(ListKind::Value(cell), items.into_iter().map(|item| (item, "")).collect(), chosen, place);
        true
    }

    /// Shows what fits the typed text: names that begin like it, and the arguments of its function.
    pub(super) fn update_assist(&self) {
        let Some((text, caret)) = self.typed() else {
            self.close_assist();
            return;
        };
        let begun = self.begun_name(&text, caret);
        let area = self.active_box();
        let origin = area.translate_point(Point::default(), self).unwrap_or_default();
        let size = area.bounds().size();
        let place = Rect::new(origin.x, origin.y, size.width.max(1.0), size.height.max(1.0));
        match begun {
            Some((range, items)) if !items.is_empty() => {
                if let Some((_, list)) = self.assist.borrow().list.as_ref() {
                    list.set_min_width(0.0);
                }
                self.show_list(ListKind::Complete(range), items, 0, place);
            }
            _ => self.close_list(),
        }
        let is_listed = self.is_list_open();
        let call = call_at(&text, caret).filter(|_| !is_listed);
        let hint = call.and_then(|(name, argument)| Some((help_of(&text[name])?, argument)));
        match hint {
            Some((help, argument)) => self.show_hint(help, argument, place),
            None => {
                let hint = self.assist.borrow().hint.as_ref().map(|(popup, _)| popup.clone());
                if let Some(hint) = hint {
                    hint.set_is_open(false);
                }
            }
        }
    }

    /// The word before the caret, with the functions, names and tables that begin with it.
    #[allow(clippy::type_complexity)]
    fn begun_name(&self, text: &str, caret: usize) -> Option<(Range<usize>, Vec<(String, &'static str)>)> {
        if self.edit_mode() == Some(CellEditMode::Point) {
            return None;
        }
        let token = tokens(text).into_iter().find(|token| token.range.end == caret)?;
        // `B` or `LOG10` can also be a cell or a name.
        let is_word = matches!(token.kind, TokenKind::Name | TokenKind::Function)
            || token.kind == TokenKind::Reference && !text[token.range.clone()].contains(['!', ':', '$']);
        let typed = text[token.range.clone()].to_uppercase();
        if !is_word || typed.is_empty() || !typed.starts_with(|character: char| character.is_alphabetic() || character == '_') {
            return None;
        }
        if help_of(&typed).is_some() && text[caret..].starts_with('(') {
            return None;
        }
        let functions = function_help().iter().filter(|help| help.name.starts_with(&typed));
        let mut items: Vec<(String, &'static str)> = functions.map(|help| (help.name.to_owned(), help.description)).collect();
        let session = self.session()?;
        session.read_workbook(|workbook| {
            let names = workbook
                .names
                .iter()
                .filter(|name| !name.is_hidden && !name.is_built_in())
                .map(|name| (name.name.to_string(), "Name"));
            let tables = workbook.sheets().flat_map(|sheet| sheet.tables.iter()).map(|table| (table.name.to_string(), "Table"));
            items.extend(names.chain(tables).filter(|(name, _)| name.to_uppercase().starts_with(&typed)));
        });
        items.sort_by_key(|(name, _)| name.to_uppercase());
        items.dedup();
        items.truncate(MOST);
        // A single one that is typed already is no help.
        if let [(only, _)] = &items[..] {
            if only.eq_ignore_ascii_case(&typed) && help_of(only).is_none() {
                items.clear();
            }
        }
        Some((token.range, items))
    }

    fn tip(&self, is_note: bool) -> (Ref<Popup>, Ref<TextBlock>) {
        let known = {
            let assist = self.assist.borrow();
            if is_note {
                assist.note.clone()
            } else {
                assist.hint.clone()
            }
        };
        if let Some(known) = known {
            return known;
        }
        let text = TextBlock::new();
        text.set_text_wrapping(TextWrapping::Wrap);
        text.set_max_width(if is_note { 280.0 } else { 520.0 });
        text.set_margin(Thickness::symmetric(6.0, 3.0));
        let tip = ToolTip::new();
        tip.set_content(Some(Rc::new(text.clone().upcast::<Control>())));
        tip.set_is_hit_test_visible(false);
        tip.set_max_width(540.0);
        let popup = popup_with(self, tip.upcast::<Control>());
        popup.set_placement(if is_note { PlacementMode::RightEdgeAlignedTop } else { PlacementMode::BottomEdgeAlignedLeft });
        let made = (popup, text);
        let mut assist = self.assist.borrow_mut();
        *(if is_note { &mut assist.note } else { &mut assist.hint }) = Some(made.clone());
        made
    }

    fn show_hint(&self, help: &ferroui_spreadsheet_core::calc::FunctionHelp, argument: usize, place: Rect) {
        let (popup, text) = self.tip(false);
        let now = help.argument_at(argument);
        let Some(inlines) = text.inlines() else {
            return;
        };
        inlines.clear();
        let add = |part: &str, is_bold: bool| {
            let run = Run::new();
            run.set_text(Some(part));
            if is_bold {
                run.set_font_weight(FontWeight::Bold);
            }
            inlines.add(run.upcast::<Inline>());
        };
        add(&format!("{}(", help.name), false);
        for (at, name) in help.argument_names().enumerate() {
            if at > 0 {
                add(", ", false);
            }
            add(name, now == Some(at));
        }
        add(")", false);
        popup.set_placement_rect(Some(place));
        popup.set_is_open(true);
    }

    // Notes

    /// Shows the note of the cell under the pointer after a moment.
    pub(super) fn hover(&self, at: Point) {
        let cell = match self.hit(at) {
            Some(Hit::Cell { cell, is_inside: true }) if self.drawing_under(at).is_none() => Some(cell),
            _ => None,
        };
        if self.assist.borrow().noted == cell {
            return;
        }
        self.close_note();
        self.assist.borrow_mut().noted = cell;
        let Some(cell) = cell else { return };
        let Some(text) = self.note_of(cell) else {
            return;
        };
        let (hovered, number) = {
            let assist = self.assist.borrow();
            (Rc::clone(&assist.hovered), assist.hovered.get())
        };
        let weak = self.to_ref().downgrade();
        let show = move || {
            if hovered.get() == number {
                if let Some(this) = weak.upgrade() {
                    this.show_note(cell, &text);
                }
            }
        };
        ferroui_base::threading::DispatcherTimer::run_once(
            show,
            std::time::Duration::from_millis(350),
            ferroui_base::threading::DispatcherPriority::BACKGROUND,
        )
        .detach();
    }

    /// What the cell says when the pointer rests on it: its comment, or where its link leads.
    fn note_of(&self, cell: CellRef) -> Option<String> {
        self.read(|_, sheet| {
            if let Some(comment) = sheet.comments.get(&cell) {
                let mut text = comment.text.text.to_string();
                for entry in &comment.thread {
                    text = format!("{text}{}{}: {}", if text.is_empty() { "" } else { "\n" }, entry.author, entry.text);
                }
                return Some(text);
            }
            let link = sheet.hyperlink_at(cell)?;
            let about = link.tooltip.as_ref().or(link.target.as_ref()).or(link.location.as_ref())?;
            Some(format!("{about}\nClick to follow."))
        })?
    }

    fn show_note(&self, cell: CellRef, text: &str) {
        let Some(place) = self.place_of(self.read(|_, sheet| sheet.merge_at(cell)).flatten().unwrap_or(RangeRef::cell(cell)))
        else {
            return;
        };
        let (popup, block) = self.tip(true);
        block.set_text(Some(text));
        popup.set_placement_rect(Some(place));
        popup.set_is_open(true);
    }

    pub(super) fn close_note(&self) {
        let popup = {
            let mut assist = self.assist.borrow_mut();
            assist.noted = None;
            assist.hovered.set(assist.hovered.get() + 1);
            assist.note.as_ref().map(|(popup, _)| popup.clone())
        };
        if let Some(popup) = popup {
            popup.set_is_open(false);
        }
    }

    /// Shows what the rule of the active cell asks for.
    pub(super) fn show_prompt(&self) {
        let Some(session) = self.session() else {
            return;
        };
        let cell = session.active_cell();
        let prompt = self.read(|_, sheet| {
            let rule = sheet.validation_at(cell).filter(|rule| rule.show_input_message)?;
            let (title, text) = (rule.prompt_title.to_string(), rule.prompt.to_string());
            match (title.is_empty(), text.is_empty()) {
                (true, true) => None,
                (false, false) => Some(format!("{title}\n{text}")),
                _ => Some(title + &text),
            }
        });
        if let Some(text) = prompt.flatten() {
            self.show_note(cell, &text);
        }
    }
}

/// The texts of a column around a cell, each one once.
fn entries_near(
    workbook: &ferroui_spreadsheet_core::Workbook,
    sheet: ferroui_spreadsheet_core::SheetId,
    cell: CellRef,
) -> Vec<String> {
    let Some(worksheet) = workbook.sheet(sheet) else {
        return Vec::new();
    };
    let is_text =
        |row: &u32| !matches!(worksheet.cells.value(CellRef::new(*row, cell.column)), ferroui_spreadsheet_core::CellValue::Empty);
    let above = (0..cell.row).rev().take_while(is_text).take(MOST_ITEMS);
    let below = (cell.row + 1..ferroui_spreadsheet_core::MAX_ROWS).take_while(is_text).take(MOST_ITEMS);
    let texts = above.chain(below).filter_map(|row| match worksheet.cells.value(CellRef::new(row, cell.column)) {
        ferroui_spreadsheet_core::CellValue::Text(text) => Some(text.to_string()),
        _ => None,
    });
    let mut entries: Vec<String> = texts.collect();
    entries.sort_by_key(|text| text.to_lowercase());
    entries.dedup();
    entries
}
