//! Typing into a cell: in the box above it, in the formula bar, and by clicks on other cells.

use super::keyboard::{platform_keys, rows_of};
use super::typing::{self, closed, decorations, difference, references, text_of, to_byte, to_units, Fonts};
use super::SpreadsheetGrid;
use crate::session::SpreadsheetSession;
use crate::util::brush;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::VerticalAlignment as BoxAlignment;
use ferroui_base::media::{FontStyle, FontWeight, TextAlignment, TextDecorationLocation, TextWrapping};
use ferroui_base::{Point, Rect, Ref, Size, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::documents::{CharacterFormat, TextHighlightRange, TextHighlighter};
use ferroui_controls::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
use ferroui_controls::{Decorator, RichEditBox, ScrollViewer};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::Entry;
use ferroui_spreadsheet_core::formula::tokens::{cycle_absolute, takes_reference};
use ferroui_spreadsheet_core::formula::{Area, Reference, SheetPrefix};
use ferroui_spreadsheet_core::navigate::Direction;
use ferroui_spreadsheet_core::style::{Fill, HorizontalAlignment, PatternType, Underline, VerticalAlignment};
use ferroui_spreadsheet_core::validation::ErrorStyle;
use ferroui_spreadsheet_core::worksheet::RichText;
use ferroui_spreadsheet_core::{EditError, FormulaKind, SheetId, Workbook};
use ferroui_spreadsheet_rendering::{Frame, Hit};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// What the arrows do while a cell is typed into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellEditMode {
    /// They leave the cell, or name another cell in a formula.
    Enter,
    /// They move the caret.
    Edit,
    /// They move the reference that was written last.
    Point,
}

/// The answer to a question about a value that a cell does not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridAnswer {
    /// The value is taken all the same.
    Accept,
    /// The cell is typed into again.
    Retry,
    Cancel,
}

/// A value breaks the rule of its cell.
pub struct GridQuestion {
    pub style: ErrorStyle,
    pub title: String,
    pub text: String,
    pub answer: Rc<dyn Fn(GridAnswer)>,
}

/// What happens to a text when typing ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Commit {
    /// It goes into its cell, and the cell next to it is active then.
    Move(Option<Direction>),
    /// It goes into all selected cells.
    Fill,
    /// It is one formula for an array in the selected cells.
    Array,
}

/// The reference that the last click or arrow wrote.
#[derive(Clone, Debug)]
struct Pointed {
    /// In bytes of the text.
    range: Range<usize>,
    sheet: SheetId,
    start: CellRef,
    end: CellRef,
}

/// A cell that is typed into.
pub(super) struct Editing {
    pub sheet: SheetId,
    pub cell: CellRef,
    /// The cell, or the merged range it is in.
    pub range: RangeRef,
    pub mode: CellEditMode,
    /// The text now, as both boxes have it.
    text: String,
    /// The text that the cell had.
    before: String,
    /// Whether the keys go to the formula bar.
    is_in_bar: bool,
    pointed: Option<Pointed>,
    fonts: Fonts,
}

/// The colors of the references in a formula.
const REFERENCE_COLORS: [u32; 7] = [0xFF2F_6FD0, 0xFFC0_392B, 0xFF7D_3CB5, 0xFF1E_8449, 0xFFB9_5E00, 0xFF0E_7C86, 0xFFB0_2A7A];
/// The background of a selected reference, over the cells.
const REFERENCE_FILL: u32 = 0x18FF_FFFF;

/// Where the box is above the cells.
#[derive(Clone, Copy, Debug)]
struct BoxPlace {
    /// The cell in the grid.
    cell: Rect,
    /// The distance of the text from the edges of the cell.
    pad: f64,
    /// The cell breaks its text into lines.
    is_wrapped: bool,
    horizontal: HorizontalAlignment,
    vertical: VerticalAlignment,
    is_visible: bool,
}

/// Gives a box for rich text the look of plain text: no frame, no room around it.
pub(crate) fn make_plain(text_box: &RichEditBox, scrolls: bool) {
    text_box.set_template(Some(FuncControlTemplate::new(move |_, scope| {
        let name = Some("ContentElement".to_owned());
        if scrolls {
            let host = ScrollViewer::new();
            host.set_name(name);
            host.set_is_tab_stop(false);
            host.register_in_name_scope(&**scope).upcast()
        } else {
            let host = Decorator::new();
            host.set_name(name);
            host.register_in_name_scope(&**scope).upcast()
        }
    })));
    text_box.set_padding(Thickness::uniform(0.0));
    text_box.set_border_thickness(Thickness::uniform(0.0));
    text_box.set_min_height(0.0);
    text_box.set_min_width(0.0);
    text_box.set_background(None);
    text_box.set_focus_adorner(None);
    text_box.set_context_flyout(None);
    text_box.set_vertical_alignment(BoxAlignment::Top);
}

pub(super) fn register() {
    // A locked cell says why it takes no text.
    InputElement::text_input_event()
        .add_class_handler_with::<SpreadsheetGrid>(
            |grid, e| {
                let is_typed = e.text.as_ref().is_some_and(|text| !text.is_empty());
                if !e.handled() && is_typed && grid.editing.borrow().is_none() {
                    if let Some(text) = e.text.as_ref().filter(|_| grid.takes_shape_text()) {
                        grid.type_shape_text(text);
                        e.set_handled(true);
                    } else if !grid.selected_drawings().is_empty() {
                        e.set_handled(true);
                    } else if let Err(error) = grid.can_edit() {
                        if let Some(session) = grid.session().filter(|_| !grid.is_read_only()) {
                            session.report(&error);
                        }
                        e.set_handled(true);
                    }
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        )
        .detach();
}

/// What a value that is typed changes in the workbook.
type EntryChange = dyn Fn(&mut Workbook) -> Result<(), EditError>;

/// The formula that gets what a pivot table shows in a cell.
fn pivot_query(workbook: &Workbook, sheet: SheetId, cell: CellRef, prefix: Option<SheetPrefix>) -> Option<String> {
    let table = workbook.pivot_at(sheet, cell)?;
    let formula = table.formula_of(workbook.pivot_cache(table.cache)?, cell, workbook.dates, prefix)?;
    Some(formula.to_string())
}

impl SpreadsheetGrid {
    pub(super) fn set_up_cell_box(&self) {
        let text_box = &self.cell_box;
        make_plain(text_box, false);
        text_box.set_opacity(0.0);
        text_box.set_is_hit_test_visible(false);
        text_box.set_text_wrapping(TextWrapping::Wrap);
        text_box.set_is_tab_stop(false);
        self.cell_back.set_is_hit_test_visible(false);
        self.cell_back.set_is_visible(false);
        let weak = self.to_ref().downgrade();
        text_box
            .editor()
            .changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_box_changed(false);
                }
            })
            .detach();
    }

    /// Takes the box of a formula bar. It shows the active cell, and what is typed in it is the same
    /// as in the cell.
    pub fn set_formula_bar(&self, bar: Option<&Ref<RichEditBox>>) {
        *self.bar_changes.borrow_mut() = Vec::new();
        *self.bar.borrow_mut() = bar.cloned();
        let Some(bar) = bar else { return };
        let with = |action: fn(&Self)| {
            let weak = self.to_ref().downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    action(&this);
                }
            }
        };
        let changed = bar.editor().changed(with(|this| this.on_box_changed(true)));
        let begin = with(|this| {
            if this.editing.borrow().is_none() {
                this.begin_edit_in_bar();
            } else {
                this.set_in_bar(true);
            }
        });
        let focused = bar.add_handler(InputElement::got_focus_event(), move |_, _| begin());
        let weak = self.to_ref().downgrade();
        let keys = bar.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                let Some(this) = weak.upgrade() else { return };
                let is_composing = this.bar.borrow().as_ref().is_some_and(|bar| bar.editor().is_composing());
                if e.handled() || is_composing || this.edit_mode().is_none() {
                    return;
                }
                if this.assist_key(e) || this.edit_key(e) {
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        *self.bar_changes.borrow_mut() = vec![
            changed,
            crate::util::handled(bar, InputElement::got_focus_event(), focused),
            crate::util::handled(bar, InputElement::key_down_event(), keys),
        ];
        self.show_cell_in_bar();
    }

    /// How the active cell is typed into; `None` while it is not.
    pub fn edit_mode(&self) -> Option<CellEditMode> {
        self.editing.borrow().as_ref().map(|editing| editing.mode)
    }

    /// The text that is typed.
    pub fn edit_text(&self) -> Option<String> {
        self.editing.borrow().as_ref().map(|editing| editing.text.clone())
    }

    fn can_edit(&self) -> Result<(), EditError> {
        let Some(session) = self.session() else {
            return Err(EditError::NoData);
        };
        if self.shows_chart_sheet() {
            return Err(EditError::ChartSheet);
        }
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let is_open = session.read_workbook(|workbook| workbook.is_open(sheet, RangeRef::cell(cell)));
        if is_open && !self.is_read_only.get() {
            Ok(())
        } else {
            Err(EditError::Protected)
        }
    }

    fn start(&self, mode: CellEditMode, is_in_bar: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        if let Err(error) = self.can_edit() {
            if !self.is_read_only.get() {
                session.report(&error);
            }
            return false;
        }
        let (sheet, cell, zoom) = (session.active_sheet(), session.active_cell(), self.cells_zoom());
        let Some((range, before, font)) = self.read(|workbook, worksheet| {
            let range = worksheet.merge_at(cell).unwrap_or(RangeRef::cell(cell));
            (range, workbook.input_text(sheet, cell), workbook.styles.get(worksheet.style(cell)).font.clone())
        }) else {
            return false;
        };
        session.set_copied_cells(None);
        let fonts = session.read_workbook(|workbook| Fonts::new(font, zoom, &workbook.palette));
        *self.editing.borrow_mut() =
            Some(Editing { sheet, cell, range, mode, text: String::new(), before, is_in_bar, pointed: None, fonts });
        self.select_drawings(&[]);
        true
    }

    /// Begins to type into the active cell: with its text, or with another one.
    pub fn begin_edit(&self, mode: CellEditMode, text: Option<&str>) -> bool {
        if self.editing.borrow().is_some() {
            return false;
        }
        self.show_active_cell();
        if !self.start(mode, false) {
            return false;
        }
        self.load(text);
        self.cell_box.focus();
        true
    }

    fn begin_edit_in_bar(&self) {
        let Some(bar) = self.bar.borrow().clone() else {
            return;
        };
        let (start, end) = (bar.selection_start(), bar.selection_end());
        if self.can_edit().is_err() || !self.start(CellEditMode::Edit, true) {
            return;
        }
        self.load(None);
        bar.select(start, end);
    }

    /// Puts a text into both boxes: that of the cell with its fonts, or another one.
    fn load(&self, text: Option<&str>) {
        let Some(session) = self.session() else {
            return;
        };
        {
            let mut editing = self.editing.borrow_mut();
            let Some(editing) = editing.as_mut() else {
                return;
            };
            editing.text = text.unwrap_or(&editing.before).to_owned();
            let text = editing.text.clone();
            self.write(|| {
                // Nothing is there that could not be replaced.
                let _ = self.cell_box.set_text(&text);
                if let Some(bar) = self.bar.borrow().as_ref() {
                    let _ = bar.set_text(&text);
                }
            });
            let (sheet, cell) = (editing.sheet, editing.cell);
            session.read_workbook(|workbook| {
                let content = workbook.sheet(sheet).and_then(|sheet| sheet.cells.view(cell).runs.cloned());
                if let Some(runs) = content.filter(|_| editing.text == editing.before) {
                    let context = session.text_context();
                    self.write(|| editing.fonts.apply(&self.cell_box, &text, &runs, context, &workbook.palette));
                }
            });
            let end = text.encode_utf16().count();
            self.write(|| {
                self.cell_box.select(end, end);
                self.cell_box.editor().clear_history();
            });
        }
        self.after_text();
    }

    /// Changes a box without hearing about it.
    fn write(&self, action: impl FnOnce()) {
        let was_writing = self.is_writing.replace(true);
        action();
        self.is_writing.set(was_writing);
    }

    fn set_in_bar(&self, is_in_bar: bool) {
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
            editing.is_in_bar = is_in_bar;
            if is_in_bar {
                editing.mode = CellEditMode::Edit;
            }
        }
        self.raise_state();
    }

    /// The box that the keys go to.
    pub(super) fn active_box(&self) -> Ref<RichEditBox> {
        let is_in_bar = self.editing.borrow().as_ref().is_some_and(|editing| editing.is_in_bar);
        let bar = self.bar.borrow().clone().filter(|_| is_in_bar);
        bar.unwrap_or_else(|| self.cell_box.clone())
    }

    /// The text that is typed and the place of the caret in it, in bytes.
    pub(super) fn typed(&self) -> Option<(String, usize)> {
        let text = self.edit_text()?;
        let caret = to_byte(&text, self.active_box().caret_index());
        Some((text, caret))
    }

    fn on_box_changed(&self, is_bar: bool) {
        if self.is_writing.get() {
            return;
        }
        let text_box = if is_bar { self.bar.borrow().clone() } else { Some(self.cell_box.clone()) };
        let Some(text_box) = text_box else { return };
        let text = text_of(&text_box);
        if self.editing.borrow().is_none() {
            if text.is_empty() || is_bar {
                return;
            }
            // The first character: it is in the box already.
            if !self.start(CellEditMode::Enter, false) {
                self.write(|| {
                    let _ = text_box.set_text("");
                });
                return;
            }
            self.show_active_cell();
        }
        let old = {
            let mut editing = self.editing.borrow_mut();
            let Some(editing) = editing.as_mut() else {
                return;
            };
            if editing.text == text {
                // The caret went somewhere else.
                let caret = to_byte(&text, text_box.caret_index());
                if editing.pointed.as_ref().is_some_and(|pointed| caret != pointed.range.end) {
                    editing.pointed = None;
                }
                None
            } else {
                editing.pointed = None;
                if editing.mode == CellEditMode::Point {
                    editing.mode = CellEditMode::Enter;
                }
                Some(std::mem::replace(&mut editing.text, text.clone()))
            }
        };
        let Some(old) = old else {
            self.update_assist();
            return;
        };
        self.follow(&old, &text, is_bar);
        if !text_box.editor().is_composing() {
            self.complete_from_column(&old, &text, &text_box);
        }
        self.after_text();
    }

    /// Brings the other box to the text of the one that was typed in.
    fn follow(&self, old: &str, text: &str, is_bar: bool) {
        let other = if is_bar { Some(self.cell_box.clone()) } else { self.bar.borrow().clone() };
        let Some(other) = other else { return };
        let before = text_of(&other);
        let (range, with) = difference(if before == old { old } else { &before }, text);
        self.write(|| typing::replace(&other, &before, range, with));
    }

    /// Everything that depends on the text.
    fn after_text(&self) {
        self.color_references();
        self.place_cell_box();
        self.update_overlay();
        self.update_assist();
        self.raise_state();
    }

    /// Changes a part of the text in the box with the keys, and sets the caret behind it.
    pub(super) fn replace_typed(&self, range: Range<usize>, with: &str) {
        let Some(old) = self.edit_text() else { return };
        let text_box = self.active_box();
        let mut text = old.clone();
        text.replace_range(range.clone(), with);
        let caret = to_units(&text, range.start + with.len());
        self.write(|| {
            typing::replace(&text_box, &old, range, with);
            text_box.select(caret, caret);
        });
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
            editing.text.clone_from(&text);
            editing.pointed = None;
        }
        let is_bar = self.editing.borrow().as_ref().is_some_and(|editing| editing.is_in_bar);
        self.follow(&old, &text, is_bar);
        self.after_text();
    }

    /// Writes the rest of an entry that the column has already, selected, so that typing replaces it.
    fn complete_from_column(&self, old: &str, text: &str, text_box: &RichEditBox) {
        let (range, added) = difference(old, text);
        let is_typed = range.end == old.len() && text.ends_with(added) && added.chars().count() == 1 && added != "\n";
        let is_word = text.chars().any(|character| !character.is_numeric() && !" .,-+/:$%=".contains(character));
        let can = self.edit_mode() == Some(CellEditMode::Enter) && self.completes_entries.get();
        if !can || !is_typed || !is_word || text.starts_with(['=', '+', '-', '@', '\'']) {
            return;
        }
        let Some((sheet, cell)) = self.editing.borrow().as_ref().map(|editing| (editing.sheet, editing.cell)) else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        let found = session.read_workbook(|workbook| entry_like(workbook, sheet, cell, text));
        let Some(rest) = found else { return };
        let start = text.encode_utf16().count();
        let full = format!("{text}{rest}");
        self.write(|| {
            typing::replace(text_box, text, text.len()..text.len(), &rest);
            text_box.select(full.encode_utf16().count(), start);
        });
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
            editing.text.clone_from(&full);
        }
        let is_bar = self.editing.borrow().as_ref().is_some_and(|editing| editing.is_in_bar);
        self.follow(text, &full, is_bar);
    }

    // The place of the box

    fn box_place(&self) -> Option<BoxPlace> {
        let session = self.session()?;
        let view = self.layout()?;
        let (range, is_here) = match self.editing.borrow().as_ref() {
            Some(editing) => (editing.range, editing.sheet == session.active_sheet()),
            None => {
                let cell = session.active_cell();
                (self.read(|_, sheet| sheet.merge_at(cell))?.unwrap_or(RangeRef::cell(cell)), true)
            }
        };
        let cell = view.place(range);
        let corner = Point::new(cell.x + 1.0, cell.y + 1.0);
        let is_seen = matches!(view.hit(corner), Hit::Cell { cell, .. } if range.contains(cell));
        let alignment = self.read(|workbook, sheet| workbook.styles.get(sheet.style(range.start)).alignment)?;
        let is_formula = self.editing.borrow().as_ref().is_some_and(|editing| editing.text.starts_with('='));
        Some(BoxPlace {
            cell,
            pad: 2.0 * self.cells_zoom() + 1.0,
            is_wrapped: alignment.wrap || alignment.horizontal == HorizontalAlignment::Justify,
            horizontal: if is_formula { HorizontalAlignment::Left } else { alignment.horizontal },
            vertical: alignment.vertical,
            is_visible: is_here && is_seen,
        })
    }

    /// How wide the text may be.
    fn box_width(&self, place: &BoxPlace, size: Size) -> f64 {
        let own = place.cell.width - 2.0 * place.pad;
        let room = match place.horizontal {
            _ if place.is_wrapped => own,
            HorizontalAlignment::Right => place.cell.right() - 2.0 * place.pad,
            HorizontalAlignment::Center | HorizontalAlignment::CenterAcrossSelection => {
                let center = place.cell.center().x;
                2.0 * center.min(size.width - center) - 2.0 * place.pad
            }
            _ => size.width - place.cell.x - 2.0 * place.pad,
        };
        room.max(own).max(20.0)
    }

    pub(super) fn measure_cell_box(&self) {
        let size = self.bounds().size();
        let width = self.box_place().map_or(100.0, |place| self.box_width(&place, size));
        self.cell_box.measure(Size::new(width, f64::INFINITY));
        self.cell_back.measure(size);
    }

    pub(super) fn arrange_cell_box(&self, size: Size) {
        let Some(place) = self.box_place() else {
            self.cell_box.arrange(Rect::new(0.0, 0.0, 1.0, 1.0));
            self.cell_back.arrange(Rect::new(0.0, 0.0, 1.0, 1.0));
            return;
        };
        let width = self.box_width(&place, size);
        if (self.cell_box.desired_size().width - width).abs() > 0.01 {
            self.cell_box.measure(Size::new(width, f64::INFINITY));
        }
        let text = self.cell_box.desired_size();
        // Some room for the caret and the next character.
        let own = (place.cell.width - 2.0 * place.pad).max(1.0);
        let wide = if place.is_wrapped { own } else { (text.width + 4.0 * self.cells_zoom()).clamp(own, width.max(own)) };
        let left = match place.horizontal {
            HorizontalAlignment::Right => place.cell.right() - place.pad - wide,
            HorizontalAlignment::Center | HorizontalAlignment::CenterAcrossSelection => place.cell.center().x - wide / 2.0,
            _ => place.cell.x + place.pad,
        };
        let free = (place.cell.height - text.height).max(0.0);
        let top = match place.vertical {
            VerticalAlignment::Top | VerticalAlignment::Justify => 0.0,
            VerticalAlignment::Center | VerticalAlignment::Distributed => free / 2.0,
            VerticalAlignment::Bottom => free,
        };
        self.cell_box.arrange(Rect::new(left, place.cell.y + top, wide, text.height.max(1.0)));
        let back = Rect::new(left - place.pad, place.cell.y, wide + 2.0 * place.pad, place.cell.height.max(text.height));
        self.cell_back.arrange(back);
    }

    /// Puts the box where the cell is now, with the look of the cell.
    pub(super) fn place_cell_box(&self) {
        let Some(session) = self.session() else {
            return;
        };
        self.name_cell_box(&session);
        let is_editing = self.editing.borrow().is_some();
        let Some(place) = self.box_place() else {
            return;
        };
        let (cell, zoom) =
            (self.editing.borrow().as_ref().map_or_else(|| session.active_cell(), |editing| editing.cell), self.cells_zoom());
        let sheet = self.editing.borrow().as_ref().map_or_else(|| session.active_sheet(), |editing| editing.sheet);
        let look = session.read_workbook(|workbook| {
            let style = workbook.styles.get(workbook.sheet(sheet)?.style(cell));
            let back = match &style.fill {
                Fill::Pattern { pattern: PatternType::Solid, foreground, .. } => workbook.palette.resolve(*foreground),
                _ => None,
            };
            Some((style.font.clone(), workbook.palette.resolve(style.font.color), back))
        });
        let Some((font, ink, back)) = look else {
            return;
        };
        let text_box = &self.cell_box;
        self.write(|| {
            text_box.set_font_family(typing::family(session.text_context(), &font));
            text_box.set_font_size(font.size.0 * ferroui_spreadsheet_rendering::PIXELS_PER_POINT * zoom);
            text_box.set_font_weight(if font.bold { FontWeight::Bold } else { FontWeight::Normal });
            text_box.set_font_style(if font.italic { FontStyle::Italic } else { FontStyle::Normal });
            let parts = [
                (font.underline != Underline::None, TextDecorationLocation::Underline),
                (font.strikethrough, TextDecorationLocation::Strikethrough),
            ];
            let has_decorations = parts.iter().any(|(is_on, _)| *is_on);
            let lines = || decorations(parts.into_iter().filter(|(is_on, _)| *is_on).map(|(_, location)| location));
            text_box.set_text_decorations(has_decorations.then(lines));
            let paper = back.unwrap_or(self.colors.get().paper);
            let ink = ink.unwrap_or(self.colors.get().ink);
            text_box.set_foreground(Some(brush(ink)));
            text_box.set_caret_brush(Some(brush(if super::luminance(paper) < 0.5 { 0xFFFF_FFFF } else { 0xFF00_0000 })));
            self.cell_back.set_background(Some(brush(paper)));
            text_box.set_text_alignment(match place.horizontal {
                HorizontalAlignment::Right => TextAlignment::Right,
                HorizontalAlignment::Center | HorizontalAlignment::CenterAcrossSelection => TextAlignment::Center,
                _ => TextAlignment::Left,
            });
        });
        let is_shown = is_editing && place.is_visible;
        text_box.set_opacity(if is_shown { 1.0 } else { 0.0 });
        text_box.set_is_hit_test_visible(is_shown);
        self.cell_back.set_is_visible(is_shown);
        text_box.invalidate_measure();
        self.invalidate_measure();
        self.invalidate_arrange();
    }

    /// Where the box is while it is typed in, with the room around its text.
    pub(super) fn edited_area(&self) -> Option<Rect> {
        self.cell_back.is_visible().then(|| self.cell_back.bounds())
    }

    /// Shows the text of the active cell in the formula bar.
    /// Tells screen readers which cell the box stands for: it has the focus.
    fn name_cell_box(&self, session: &SpreadsheetSession) {
        let name = crate::automation::name_of_selection(session);
        if AutomationProperties::get_name(&self.cell_box) != name {
            AutomationProperties::set_name(&self.cell_box, name.as_deref());
        }
    }

    pub(super) fn show_cell_in_bar(&self) {
        if self.editing.borrow().is_some() {
            return;
        }
        let Some(bar) = self.bar.borrow().clone() else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let has_drawings = !self.selected_drawings().is_empty();
        let text = if has_drawings { String::new() } else { session.read_workbook(|workbook| workbook.input_text(sheet, cell)) };
        bar.set_is_read_only(has_drawings || self.can_edit().is_err());
        if text_of(&bar) != text {
            self.write(|| {
                let _ = bar.set_text(&text);
            });
        }
    }

    fn show_active_cell(&self) {
        if let Some(session) = self.session() {
            self.show_range(RangeRef::cell(session.active_cell()));
        }
    }

    // References

    /// The references of the text with their colors; equal ones have the same.
    fn colored_references(text: &str) -> Vec<(Range<usize>, Reference, u32)> {
        let mut known: Vec<Reference> = Vec::new();
        let colored = references(text).into_iter().map(|(range, reference)| {
            let key = Reference { sheet: reference.sheet.clone(), area: Area::relative(reference.area.range()) };
            let place = known.iter().position(|other| *other == key).unwrap_or_else(|| {
                known.push(key);
                known.len() - 1
            });
            (range, reference, REFERENCE_COLORS[place % REFERENCE_COLORS.len()])
        });
        colored.collect()
    }

    fn color_references(&self) {
        let Some(text) = self.edit_text() else { return };
        let colored = Self::colored_references(&text);
        let boxes = [Some(self.cell_box.clone()), self.bar.borrow().clone()];
        for text_box in boxes.into_iter().flatten() {
            let highlighters = text_box.text_highlighters();
            highlighters.clear();
            for (range, _, color) in &colored {
                let highlighter = TextHighlighter::new();
                let (start, end) = (to_units(&text, range.start), to_units(&text, range.end));
                let (Ok(start), Ok(length)) = (i32::try_from(start), i32::try_from(end - start)) else {
                    continue;
                };
                highlighter.ranges().add(TextHighlightRange::new(start, length));
                // Brushes of one color can be used everywhere.
                let _ = highlighter.set_foreground(Some(brush(*color)));
                let _ = highlighter.set_background(Some(brush(0x00FF_FFFF)));
                highlighters.add(highlighter);
            }
        }
    }

    /// The frames around the cells that the formula names.
    pub(super) fn edit_frames(&self, editing: &Editing, session: &SpreadsheetSession) -> Vec<Frame> {
        let active = session.active_sheet();
        let workbook = session.workbook();
        let mut frames = Vec::new();
        for (range, reference, color) in Self::colored_references(&editing.text) {
            let Some((sheet, cells)) = workbook.range_of(&reference, editing.sheet) else {
                continue;
            };
            if sheet != active {
                continue;
            }
            let is_pointed = editing.pointed.as_ref().is_some_and(|pointed| pointed.range == range);
            frames.push(Frame {
                range: cells,
                color,
                fill: Some(color & 0x00FF_FFFF | REFERENCE_FILL & 0xFF00_0000),
                thickness: if is_pointed { 2.0 } else { 1.0 },
                dashes: is_pointed.then(|| self.march.get()),
                has_handles: !is_pointed,
            });
        }
        frames
    }

    /// The references that are on the worksheet that is shown: where they are in the text and what
    /// they name.
    pub(super) fn shown_references(&self) -> Vec<(Range<usize>, Reference, RangeRef)> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let editing = self.editing.borrow();
        let Some(editing) = editing.as_ref() else {
            return Vec::new();
        };
        let (active, workbook) = (session.active_sheet(), session.workbook());
        let shown = references(&editing.text).into_iter().filter_map(|(range, reference)| {
            let (sheet, cells) = workbook.range_of(&reference, editing.sheet)?;
            (sheet == active).then_some((range, reference, cells))
        });
        shown.collect()
    }

    /// Makes a reference of the formula name other cells.
    pub(super) fn move_reference(&self, at: usize, range: RangeRef) {
        let found = self.edit_text().and_then(|text| references(&text).into_iter().find(|(place, _)| place.start == at));
        let Some((place, mut reference)) = found else {
            return;
        };
        reference.area = reference.area.moved_to(range);
        let text = typing::text_of_reference(reference);
        self.replace_typed(place, &text);
    }

    /// Whether a click on a cell writes the cell into the formula.
    pub fn is_pointing(&self) -> bool {
        let has_pointed = self.editing.borrow().as_ref().is_some_and(|editing| editing.pointed.is_some());
        has_pointed || self.typed().is_some_and(|(text, caret)| takes_reference(&text, caret))
    }

    /// Writes the cells between two cells of the worksheet that is shown into the formula, in the
    /// place of those that were written last.
    pub(super) fn point_at(&self, start: CellRef, end: CellRef) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let Some((text, caret)) = self.typed() else {
            return false;
        };
        let (home, pointed) = match self.editing.borrow().as_ref() {
            Some(editing) => (editing.sheet, editing.pointed.clone()),
            None => return false,
        };
        let place = match pointed {
            Some(pointed) => pointed.range,
            None if takes_reference(&text, caret) => caret..caret,
            None => return false,
        };
        let Some(range) = self.read(|_, worksheet| {
            let range = super::selection::between(worksheet, start, end);
            // A merged range is named by its first cell.
            if worksheet.merge_at(start) == Some(range) {
                RangeRef::cell(range.start)
            } else {
                range
            }
        }) else {
            return false;
        };
        let name = session.read_workbook(|workbook| workbook.sheet(sheet).map(|sheet| sheet.name.clone()));
        let prefix = name.filter(|_| sheet != home).map(|first| SheetPrefix { workbook: None, first, last: None });
        let query = (start == end && self.writes_pivot_queries.get())
            .then(|| session.read_workbook(|workbook| pivot_query(workbook, sheet, start, prefix.clone())))
            .flatten();
        let written =
            query.unwrap_or_else(|| typing::text_of_reference(Reference { sheet: prefix, area: Area::relative(range) }));
        self.replace_typed(place.clone(), &written);
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
            editing.pointed = Some(Pointed { range: place.start..place.start + written.len(), sheet, start, end });
            if editing.mode == CellEditMode::Enter {
                editing.mode = CellEditMode::Point;
            }
        }
        self.start_marching();
        self.update_overlay();
        self.raise_state();
        true
    }

    /// The cells that were written last, when they are on the worksheet that is shown.
    pub(super) fn pointed_cells(&self) -> Option<(CellRef, CellRef)> {
        let sheet = self.session()?.active_sheet();
        let editing = self.editing.borrow();
        let pointed = editing.as_ref()?.pointed.as_ref().filter(|pointed| pointed.sheet == sheet)?;
        Some((pointed.start, pointed.end))
    }

    fn point_by_key(&self, direction: Direction, extends: bool, to_edge: bool) -> bool {
        let Some(own) = self.editing.borrow().as_ref().map(|editing| editing.cell) else {
            return false;
        };
        let (start, end) = self.pointed_cells().unwrap_or((own, own));
        let next = self.read(|_, sheet| if to_edge { sheet.edge_from(end, direction) } else { sheet.step_from(end, direction) });
        let Some(next) = next else { return false };
        let is_done = self.point_at(if extends { start } else { next }, next);
        if is_done {
            self.show_range(RangeRef::cell(next));
        }
        is_done
    }

    // The keys

    pub(super) fn edit_key(&self, e: &KeyEventArgs) -> bool {
        let keys = platform_keys();
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let alt = e.key_modifiers.contains(KeyModifiers::ALT);
        let Some(mode) = self.edit_mode() else {
            return false;
        };
        let is_mirrored = self.is_mirrored();
        match e.key {
            Key::Escape => {
                self.cancel_edit();
            }
            Key::Enter if alt => {
                if let Some((text, caret)) = self.typed() {
                    let text_box = self.active_box();
                    let (start, end) = (to_byte(&text, text_box.selection_start()), to_byte(&text, text_box.selection_end()));
                    let range = if start == end { caret..caret } else { start.min(end)..start.max(end) };
                    self.replace_typed(range, "\n");
                }
            }
            Key::Enter => {
                self.commit(match (command, shift) {
                    (true, true) => Commit::Array,
                    (true, false) => Commit::Fill,
                    (false, _) => Commit::Move(Some(if shift { Direction::Up } else { Direction::Down })),
                });
            }
            Key::Tab if !command && !alt => {
                self.commit(Commit::Move(Some(if shift { Direction::Left } else { Direction::Right })));
            }
            Key::F2 if !command && !alt && !shift => {
                if let Some(editing) = self.editing.borrow_mut().as_mut() {
                    editing.mode = if editing.mode == CellEditMode::Edit { CellEditMode::Enter } else { CellEditMode::Edit };
                    editing.pointed = None;
                }
                self.update_overlay();
                self.raise_state();
            }
            Key::F4 if !command && !alt => {
                if let Some((text, caret)) = self.typed() {
                    let pointed = self.editing.borrow().as_ref().and_then(|editing| editing.pointed.clone());
                    if let Some((range, new)) = cycle_absolute(&text, caret) {
                        let length = new.len();
                        self.replace_typed(range.clone(), &new);
                        // The arrows still move it.
                        if let Some(editing) = self.editing.borrow_mut().as_mut() {
                            let place = range.start..range.start + length;
                            editing.pointed = pointed.map(|pointed| Pointed { range: place, ..pointed });
                        }
                    }
                }
            }
            Key::Up | Key::Down | Key::Left | Key::Right if mode != CellEditMode::Edit && !alt => {
                let direction = match e.key {
                    Key::Up => Direction::Up,
                    Key::Down => Direction::Down,
                    Key::Left if !is_mirrored => Direction::Left,
                    Key::Right if is_mirrored => Direction::Left,
                    _ => Direction::Right,
                };
                if self.is_pointing() {
                    return self.point_by_key(direction, shift, command) || command;
                }
                if self.commit(Commit::Move(None)) {
                    self.move_by_key(direction, shift, command);
                }
            }
            Key::Home | Key::End | Key::PageUp | Key::PageDown if mode != CellEditMode::Edit => {
                if self.commit(Commit::Move(None)) {
                    return self.ready_key(e);
                }
            }
            _ => return false,
        }
        true
    }

    // The end

    /// Takes the typed text into the cell. Says whether the cell is not typed into any more.
    pub fn finish_edit(&self) -> bool {
        self.commit(Commit::Move(None))
    }

    /// Gives up what was typed.
    pub fn cancel_edit(&self) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        if let Some(session) = self.session() {
            session.activate(editing.sheet);
        }
        self.leave();
    }

    fn leave(&self) {
        *self.editing.borrow_mut() = None;
        self.close_assist();
        let had_focus = self.bar.borrow().as_ref().is_some_and(|bar| bar.is_keyboard_focus_within());
        self.write(|| {
            // An input method must not write into the next cell.
            let _ = self.cell_box.cancel_composition();
            self.cell_box.text_highlighters().clear();
            let _ = self.cell_box.set_text("");
            if let Some(bar) = self.bar.borrow().as_ref() {
                bar.text_highlighters().clear();
            }
        });
        if had_focus {
            self.focus_cells();
        }
        self.show_cell_in_bar();
        self.place_cell_box();
        self.update_marches();
        self.update_overlay();
        self.raise_state();
    }

    pub(super) fn commit(&self, how: Commit) -> bool {
        let Some(session) = self.session() else {
            return true;
        };
        for text_box in [Some(self.cell_box.clone()), self.bar.borrow().clone()].into_iter().flatten() {
            let editor = text_box.editor();
            if let Some(range) = editor.active_composition_range() {
                // What the input method shows is what was typed.
                let text = text_of(&text_box);
                let typed = text[to_byte(&text, range.start)..to_byte(&text, range.end)].to_owned();
                let _ = text_box.commit_composition(&typed);
            }
        }
        let (sheet, cell, text, before, runs) = {
            let editing = self.editing.borrow();
            let Some(editing) = editing.as_ref() else {
                drop(editing);
                if let Commit::Move(Some(direction)) = how {
                    self.advance(direction);
                }
                return true;
            };
            let runs = editing.fonts.runs(&self.cell_box.rich_document().snapshot());
            (editing.sheet, editing.cell, editing.text.clone(), editing.before.clone(), runs)
        };
        session.activate(sheet);
        let had_runs =
            session.read_workbook(|workbook| workbook.sheet(sheet).and_then(|sheet| sheet.cells.view(cell).runs.cloned()));
        if text == before && runs == had_runs && how != Commit::Fill && how != Commit::Array {
            self.end(how);
            return true;
        }
        let ranges = match how {
            Commit::Move(_) => vec![RangeRef::cell(cell)],
            Commit::Fill => session.selection(),
            Commit::Array => vec![self.array_range(&session, sheet, cell)],
        };
        let text = closed(text);
        let is_formula = text.trim_start().starts_with(['=', '+', '-', '@']);
        let now = crate::session::now();
        let change = {
            let (text, ranges, runs) = (text.clone(), ranges.clone(), runs.filter(|_| !is_formula));
            let enter = move |workbook: &mut Workbook, sheet: SheetId| match (&how, &runs) {
                (Commit::Array, _) => workbook.enter_array(sheet, ranges[0], &text),
                (_, Some(runs)) => {
                    let rich = RichText { text: Arc::from(text.as_str()), runs: Some(Arc::clone(runs)) };
                    // A text with fonts goes into each cell after the normal text has shown that it may.
                    workbook.enter(sheet, &ranges, cell, Entry { text: &text, now })?;
                    ranges.iter().flat_map(|range| range.cells()).try_for_each(|cell| workbook.enter_rich(sheet, cell, &rich))
                }
                _ => workbook.enter(sheet, &ranges, cell, Entry { text: &text, now }),
            };
            // Each worksheet that is selected gets the same.
            move |workbook: &mut Workbook| {
                if workbook.active_sheet == sheet {
                    workbook.for_group(&enter)
                } else {
                    enter(workbook, sheet)
                }
            }
        };
        if let Some(question) = self.broken_rule(&session, sheet, cell, &change) {
            self.ask(question, Rc::new(change), how, &text);
            return false;
        }
        self.apply_text(&change, how, &text)
    }

    /// The cells for a formula of an array: those it is in already, or the selected ones.
    fn array_range(&self, session: &SpreadsheetSession, sheet: SheetId, cell: CellRef) -> RangeRef {
        let own = session.read_workbook(|workbook| match workbook.sheet(sheet)?.cells.formula(cell)?.kind {
            FormulaKind::Array(range) => Some(range),
            _ => None,
        });
        own.or_else(|| session.selection().last().copied()).unwrap_or(RangeRef::cell(cell))
    }

    fn apply_text(&self, change: &dyn Fn(&mut Workbook) -> Result<(), EditError>, how: Commit, text: &str) -> bool {
        let Some(session) = self.session() else {
            return true;
        };
        let Some((cell, range)) = self.editing.borrow().as_ref().map(|editing| (editing.cell, editing.range)) else {
            return true;
        };
        let mut ranges = if how == Commit::Move(None) { vec![range] } else { session.selection() };
        ranges.push(range);
        let shown: String = text.chars().take(20).collect();
        let name = format!("Typing \"{shown}{}\" in {cell}", if shown.len() < text.len() { "…" } else { "" });
        // The box is closed first: what hears about the edit looks at the cell.
        let editing = self.editing.take();
        match session.try_edit(name, Some(rows_of(&ranges)), |workbook| change(workbook)) {
            Ok(()) => {
                self.end(how);
                self.tell_cycles(&session);
                true
            }
            Err(error) => {
                *self.editing.borrow_mut() = editing;
                self.place_cell_box();
                self.update_overlay();
                if let EditError::Formula(error) = &error {
                    let at = to_units(text, error.position.min(text.len()));
                    let text_box = self.active_box();
                    self.write(|| text_box.select(at, at));
                    if let Some(editing) = self.editing.borrow_mut().as_mut() {
                        editing.mode = CellEditMode::Edit;
                    }
                }
                session.report(&error);
                false
            }
        }
    }

    fn end(&self, how: Commit) {
        self.leave();
        if let Commit::Move(Some(direction)) = how {
            self.advance(direction);
        }
    }

    /// Tells about a formula that needs its own result, once for each that is new.
    fn tell_cycles(&self, session: &SpreadsheetSession) {
        let (count, iterates) = session.read(|document| (document.cycles.len(), document.workbook().calculation.is_iterative));
        if self.known_cycles.replace(count) < count && !iterates {
            session.tell(
                "There are one or more circular references where a formula refers to its own cell either directly or \
                 indirectly. This might cause them to calculate incorrectly.",
            );
        }
    }

    // Validation

    fn broken_rule(
        &self,
        session: &SpreadsheetSession,
        sheet: SheetId,
        cell: CellRef,
        change: &dyn Fn(&mut Workbook) -> Result<(), EditError>,
    ) -> Option<(ErrorStyle, String, String)> {
        let has_rule = session.read_workbook(|workbook| {
            workbook.sheet(sheet).and_then(|sheet| sheet.validation_at(cell)).is_some_and(|rule| rule.show_error_message)
        });
        if !has_rule {
            return None;
        }
        let mut trial = session.workbook();
        change(&mut trial).ok()?;
        let environment = session.environment();
        let rule = trial.broken_validation(sheet, cell, &environment)?;
        let title = if rule.error_title.is_empty() { "Spreadsheet".to_owned() } else { rule.error_title.to_string() };
        let text = if rule.error.is_empty() {
            "This value doesn't match the data validation restrictions defined for this cell.".to_owned()
        } else {
            rule.error.to_string()
        };
        Some((rule.error_style, title, text))
    }

    /// Takes the one who asks the user about values that cells do not take.
    pub fn set_question_handler(&self, handler: impl Fn(GridQuestion) + 'static) {
        *self.questions.borrow_mut() = Some(Rc::new(handler));
    }

    fn ask(&self, (style, title, text): (ErrorStyle, String, String), change: Rc<EntryChange>, how: Commit, typed: &str) {
        let weak = self.to_ref().downgrade();
        let typed = typed.to_owned();
        let is_answered = RefCell::new(false);
        let answer = move |answer: GridAnswer| {
            let Some(this) = weak.upgrade() else { return };
            if is_answered.replace(true) {
                return;
            }
            match answer {
                GridAnswer::Accept => drop(this.apply_text(&*change, how, &typed)),
                GridAnswer::Cancel => this.cancel_edit(),
                GridAnswer::Retry => {
                    let text_box = this.active_box();
                    if let Some(editing) = this.editing.borrow_mut().as_mut() {
                        editing.mode = CellEditMode::Edit;
                    }
                    text_box.focus();
                    text_box.select_all();
                    this.raise_state();
                    return;
                }
            }
            this.focus_cells();
        };
        let handler = self.questions.borrow().clone();
        match handler {
            Some(handler) => handler(GridQuestion { style, title, text, answer: Rc::new(answer) }),
            None => {
                if let Some(session) = self.session() {
                    session.tell(text);
                }
                answer(if style == ErrorStyle::Stop { GridAnswer::Retry } else { GridAnswer::Accept });
            }
        }
    }

    // Fonts while a cell is typed into

    /// Gives the selected part of the typed text a format. Says whether a cell is typed into.
    pub(crate) fn format_typed(&self, change: &ferroui_spreadsheet_core::StyleChange) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        if self.editing.borrow().is_none() {
            return false;
        }
        let text_box = self.active_box();
        let (start, end) = (text_box.selection_start(), text_box.selection_end());
        let (start, end) = (start.min(end), start.max(end));
        let format = {
            let editing = self.editing.borrow();
            let Some(editing) = editing.as_ref() else {
                return false;
            };
            let color = change
                .font_color
                .map(|color| session.read_workbook(|workbook| workbook.palette.resolve(color)).unwrap_or(0xFF00_0000));
            let line = |is_on: bool, location| Some(is_on.then(|| decorations([location])));
            CharacterFormat {
                font_family: change.font_name.as_ref().map(|name| {
                    let font = ferroui_spreadsheet_core::style::Font { name: name.clone(), ..editing.fonts.base.clone() };
                    typing::family(session.text_context(), &font)
                }),
                font_size: change.font_size.map(|size| size.0 * editing.fonts.scale),
                font_weight: change.bold.map(|bold| if bold { FontWeight::Bold } else { FontWeight::Normal }),
                font_style: change.italic.map(|italic| if italic { FontStyle::Italic } else { FontStyle::Normal }),
                foreground: color.map(|color| Some(brush(color))),
                text_decorations: match (change.underline, change.strikethrough) {
                    (Some(underline), _) => line(underline != Underline::None, TextDecorationLocation::Underline),
                    (None, Some(is_on)) => line(is_on, TextDecorationLocation::Strikethrough),
                    (None, None) => None,
                },
                ..CharacterFormat::default()
            }
        };
        if let Ok(range) = self.cell_box.text_document().get_range(start, end) {
            self.write(|| {
                let _ = range.set_character_format(&format);
            });
        }
        self.place_cell_box();
        true
    }
}

/// The rest of the only entry near a cell of a column that begins with a text.
fn entry_like(workbook: &Workbook, sheet: SheetId, cell: CellRef, text: &str) -> Option<String> {
    /// How far entries are looked for, each way.
    const FARTHEST: u32 = 10_000;
    let worksheet = workbook.sheet(sheet)?;
    let typed = text.to_lowercase();
    let mut found: Option<String> = None;
    let above = (0..cell.row).rev().take(FARTHEST as usize);
    let below = (cell.row + 1..ferroui_spreadsheet_core::MAX_ROWS).take(FARTHEST as usize);
    for rows in [&mut above.into_iter() as &mut dyn Iterator<Item = u32>, &mut below.into_iter()] {
        for row in rows {
            let at = CellRef::new(row, cell.column);
            let value = worksheet.cells.value(at);
            // The entries end at an empty cell.
            if matches!(value, ferroui_spreadsheet_core::CellValue::Empty) {
                break;
            }
            let ferroui_spreadsheet_core::CellValue::Text(entry) = value else {
                continue;
            };
            if worksheet.cells.formula(at).is_some() || !entry.to_lowercase().starts_with(&typed) {
                continue;
            }
            let Some(rest) = entry.char_indices().nth(text.chars().count()).map(|(start, _)| &entry[start..]) else {
                continue;
            };
            match &found {
                Some(known) if known.to_lowercase() != rest.to_lowercase() => return None,
                Some(_) => {}
                None => found = Some(rest.to_owned()),
            }
        }
    }
    found.filter(|rest| !rest.is_empty())
}
