//! Content controls, and the parts of a page that are for headers and footers.

use super::{Choices, ControlHandler, WordCanvas};
use crate::commands::WordCommand;
use crate::session::WordView;
use ferroui_base::{Point, Rect};
use ferroui_word_model::edit::{Editor, Format};
use ferroui_word_model::{
    ControlAppearance, ControlKind, NumberFormat, PageKind, Position, TextRange,
};
use std::rc::Rc;

/// The size of the button at the end of a control.
const BUTTON: f64 = 16.0;

/// The content control with the caret, as it is on the pages.
pub(super) struct ControlFrame {
    pub title: String,
    /// The parts of it, one for each page.
    pub areas: Vec<Rect>,
    pub has_button: bool,
}

impl WordCanvas {
    pub(super) fn control_frame(&self) -> Option<ControlFrame> {
        if self.is_read_only() {
            return None;
        }
        if let Some(list) = self.filled_list() {
            return Some(ControlFrame {
                title: String::new(),
                areas: self.form_areas(&list),
                has_button: true,
            });
        }
        let placed = self.read(Editor::control).flatten()?;
        if placed.control.appearance == Some(ControlAppearance::Hidden) {
            return None;
        }
        let areas = self.areas_of(&placed.range);
        let kind = &placed.control.kind;
        Some(ControlFrame {
            title: placed
                .control
                .title
                .as_deref()
                .unwrap_or_default()
                .to_owned(),
            areas,
            has_button: matches!(
                kind,
                ControlKind::ComboBox(_)
                    | ControlKind::DropDown(_)
                    | ControlKind::Date(_)
                    | ControlKind::Picture
            ),
        })
    }

    /// The place of a part of the text, one for each page that is shown.
    pub(super) fn areas_of(&self, range: &TextRange) -> Vec<Rect> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let areas = self.shown_pages().into_iter().filter_map(|page| {
            let patches = session.locate(|_, locator| locator.selection(page, range));
            let bounds = patches.iter().map(|patch| patch.bounds());
            let area = bounds.reduce(|one, two| one.union(two)).or_else(|| {
                // One with nothing in it is as large as the caret.
                let caret = session.locate(|_, locator| locator.caret(&range.start, false, page));
                let bounds = caret.filter(|caret| caret.page == page)?.place.bounds();
                Some(Rect::new(bounds.x, bounds.y, 4.0, bounds.height))
            })?;
            Some(self.to_canvas_rect(page, area).inflate(2.0))
        });
        areas.collect()
    }

    /// The button that opens the list or the calendar of the control with the caret.
    pub(super) fn control_button(&self) -> Option<Rect> {
        let frame = self.control_frame().filter(|frame| frame.has_button)?;
        let last = frame.areas.last()?;
        Some(Rect::new(
            last.right(),
            last.bottom() - BUTTON,
            BUTTON,
            BUTTON,
        ))
    }

    /// Lets the application show what can be chosen for the control with the caret.
    pub fn open_control(&self) {
        let (Some(place), handler) = (self.control_button(), self.control_handler.borrow().clone())
        else {
            return;
        };
        let Some(handler) = handler else { return };
        if let Some(list) = self.filled_list() {
            handler(place, Choices::Form(&list));
        } else if let Some(placed) = self.read(Editor::control).flatten() {
            handler(place, Choices::Control(&placed));
        }
    }

    pub(crate) fn set_control_handler(&self, handler: Option<ControlHandler>) {
        *self.control_handler.borrow_mut() = handler;
    }

    /// Ticks the check box at a place.
    pub(super) fn toggle_check_at(&self, at: &Position) -> bool {
        let placed = self
            .read(|editor| editor.document().control_at(at))
            .flatten();
        let Some(placed) = placed else { return false };
        if !matches!(placed.control.kind, ControlKind::CheckBox(_)) || self.is_read_only() {
            return false;
        }
        self.edit(|editor| editor.toggle_check(&placed))
            .unwrap_or(false)
    }

    // ----- Headers and footers -----

    /// Sets the caret into the header or the footer of a page. One that is not there is made.
    pub fn open_edge(&self, page: usize, footer: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let mut page = page;
        if !self.arrangement().has_edges() {
            // Only the printed pages have them.
            self.set_view(WordView::Print);
            let focus = session.read(|editor| editor.selection().focus.clone());
            page = session.page_of(&focus, 0).unwrap_or(0);
        }
        session.layout(|layout, _| layout.ensure_page(page));
        let Some(edge) = session.layout(|layout, _| layout.page_edge(page, footer)) else {
            return false;
        };
        let old = self.focus_page.replace(page);
        let is_open = session.edit(|editor| {
            let Some(story) = editor.open_header(edge.section, footer, edge.kind) else {
                return false;
            };
            let end = editor.document().end_of(story);
            editor.set_caret(end);
            true
        });
        if !is_open {
            self.focus_page.set(old);
        }
        is_open
    }

    pub(super) fn open_edge_at(&self, page: usize, footer: bool, at: Point) {
        if !self.open_edge(page, footer) {
            return;
        }
        if let Some((_, hit)) = self.text_at(at) {
            self.select_to(hit.position, hit.trailing, false);
        }
    }

    /// The section whose header is shown on the page with the caret, and the one it is from.
    fn edge_sections(&self) -> Option<(usize, usize, bool, PageKind)> {
        let story = self.edge_story()?;
        let (owner, header) = self
            .read(|editor| editor.document().header_place(story))
            .flatten()?;
        let page = self.focus_page.get();
        let edge = self
            .session()?
            .layout(|layout, _| layout.page_edge(page, header.footer))?;
        Some((edge.section, owner, header.footer, header.kind))
    }

    /// Whether the header with the caret is the one of the section before.
    pub(crate) fn is_edge_linked(&self) -> bool {
        self.edge_sections()
            .is_some_and(|(section, owner, ..)| owner < section)
    }

    pub(crate) fn link_edge(&self) -> bool {
        let Some((section, owner, footer, kind)) = self.edge_sections() else {
            return false;
        };
        let is_linked = owner < section;
        self.edit(|editor| editor.link_header(section, footer, kind, !is_linked))
            .unwrap_or(false)
    }

    /// What the tab at a header or a footer says.
    pub(super) fn edge_label(&self, page: usize, footer: bool) -> Option<(String, bool)> {
        let edge = self
            .session()?
            .layout(|layout, _| layout.page_edge(page, footer))?;
        let sections = self.read(|editor| editor.document().sections().len())?;
        let which = match edge.kind {
            PageKind::First => "First Page ",
            PageKind::Even => "Even Page ",
            PageKind::Default => "",
        };
        let name = if footer { "Footer" } else { "Header" };
        let mut label = format!("{which}{name}");
        if sections > 1 {
            label += &format!(" -Section {}-", edge.section + 1);
        }
        let owner = edge.story.and_then(|story| {
            self.read(|editor| editor.document().header_place(story))
                .flatten()
        });
        let is_linked = owner.is_some_and(|(owner, _)| owner < edge.section);
        Some((label, is_linked))
    }

    // ----- For the buttons -----

    /// The format of the numbers of the list with the selection.
    pub(crate) fn list_format(&self, format: &Format) -> Option<NumberFormat> {
        let (list, level) = format.list??;
        self.read(|editor| {
            let document = editor.document();
            let numbering = &document.numbering;
            let level = numbering.level(list, level, &document.styles)?;
            Some(level.0.format)
        })
        .flatten()
    }

    /// Asks the application for the dialog or the pane that a command needs.
    pub(crate) fn request(&self, command: WordCommand) -> bool {
        let handler = self.request_handler.borrow().clone();
        if handler.is_some_and(|handler| handler(command)) {
            return true;
        }
        let editor = self.find_ancestor_of_type::<crate::WordEditor>(false);
        editor.is_some_and(|editor| editor.ask_for(command))
    }

    /// Whether the editor around the canvas has two views.
    pub(crate) fn is_split(&self) -> bool {
        let editor = self.find_ancestor_of_type::<crate::WordEditor>(false);
        editor.is_some_and(|editor| editor.is_split())
    }

    pub(crate) fn can_split(&self) -> bool {
        let editor = self.find_ancestor_of_type::<crate::WordEditor>(false);
        editor.is_some_and(|editor| editor.can_split())
    }

    /// How the editor around the canvas finds its zoom.
    pub(crate) fn zoom_mode(&self) -> Option<crate::ZoomMode> {
        let editor = self.find_ancestor_of_type::<crate::WordEditor>(false);
        editor.map(|editor| editor.zoom_mode())
    }

    /// Opens the panes and the dialogs for the commands that need one. The handler returns
    /// whether it has something for the command; otherwise the editor opens its own dialog.
    pub fn set_request_handler(&self, handler: Option<Rc<dyn Fn(WordCommand) -> bool>>) {
        *self.request_handler.borrow_mut() = handler;
    }
}
