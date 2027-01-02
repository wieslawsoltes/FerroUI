//! The views of a document: the printed pages, one page as wide as the window, the text alone,
//! screens for reading, and the outline.

use super::WordCanvas;
use crate::session::{WordSession, WordView};
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Point, Rect};
use ferroui_word_layout::{Arrangement, Reach};
use ferroui_word_model::{Position, StoryId};
use std::rc::Rc;

/// The narrowest page of the web view.
const LEAST_WIDTH: f64 = 120.0;
/// The room at both sides of the text of a screen.
const READING_EDGES: f64 = 96.0;

/// A place in the text, and how far below the top of what is seen it is.
#[derive(Clone, Debug)]
pub(super) struct Anchor {
    position: Position,
    offset: f64,
}

impl WordCanvas {
    pub fn view(&self) -> WordView {
        self.session()
            .map_or(WordView::Print, |session| session.view_options().view)
    }

    /// Shows the document in another view.
    pub fn set_view(&self, view: WordView) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        if view != WordView::Print {
            self.leave_edge();
            self.cancel_drag();
        }
        let mut options = session.view_options();
        options.view = view;
        session.set_view_options(options);
        true
    }

    /// Where the pages are beside each other or below each other without a gap.
    pub(super) fn arrangement(&self) -> Arrangement {
        self.session().map_or(Arrangement::Print, |session| {
            session.view_options().layout.arrangement
        })
    }

    /// How wide a screen is at least, so that the text has the lines it has on paper.
    fn reading_width(session: &WordSession) -> f64 {
        session.layout(|layout, _| layout.text_width()) + READING_EDGES
    }

    /// The zoom at which screens show the text as large as it can be.
    pub(crate) fn reading_zoom(&self) -> Option<f64> {
        let session = self.session()?;
        let seen = self.viewport.get();
        let width = Self::reading_width(&session);
        let columns = if seen.width >= width * 1.3 { 2.0 } else { 1.0 };
        (seen.width > 1.0).then(|| (seen.width / (columns * width)).clamp(0.5, 1.6))
    }

    /// How many pages a screen has beside each other.
    pub(super) fn reading_columns(&self, session: &WordSession) -> usize {
        let width = Self::reading_width(session) * self.zoom.get();
        ((self.viewport.get().width / width + 0.01) as usize).clamp(1, 2)
    }

    fn wanted(&self, session: &WordSession) -> Option<Arrangement> {
        let (seen, zoom) = (self.viewport.get(), self.zoom.get());
        let is_known = seen.width > 1.0 && seen.height > 1.0;
        match session.view_options().view {
            WordView::Print => Some(Arrangement::Print),
            WordView::Draft => Some(Arrangement::Draft),
            _ if !is_known => None,
            WordView::Web | WordView::Outline => Some(Arrangement::Web {
                width: (seen.width / zoom).max(LEAST_WIDTH),
            }),
            WordView::Read => {
                let most = Self::reading_width(session) * 1.25;
                let columns = self.reading_columns(session) as f64;
                Some(Arrangement::Read {
                    width: (seen.width / (columns * zoom)).clamp(LEAST_WIDTH, most),
                    height: (seen.height / zoom).max(LEAST_WIDTH),
                })
            }
        }
    }

    /// Lays the pages out as the view and the room for it want them. The text that is seen stays
    /// where it is.
    pub(super) fn rearrange(&self) {
        // Two views would never agree.
        let session = self.session().filter(|_| !self.is_aside.get());
        let Some(session) = session else {
            return;
        };
        let mut options = session.view_options();
        let Some(wanted) = self.wanted(&session) else {
            return;
        };
        let is_outline = options.view == WordView::Outline;
        let outline = is_outline.then_some(options.outlining);
        if options.layout.arrangement == wanted && options.layout.outline == outline {
            return;
        }
        // While the size changes quickly, the first place counts.
        let is_waiting = self.anchor.borrow().is_some();
        let anchor = if is_waiting { None } else { self.find_anchor() };
        options.layout.arrangement = wanted;
        options.layout.outline = outline;
        session.set_view_options(options);
        self.invalidate_visual();
        if let Some(anchor) = anchor {
            *self.anchor.borrow_mut() = Some(anchor);
            let weak = self.to_ref().downgrade();
            let restore = move || {
                if let Some(this) = weak.upgrade() {
                    this.restore_anchor();
                }
            };
            Dispatcher::ui_thread().post_local(restore, DispatcherPriority::LOADED);
        }
    }

    /// The caret where it is seen, or else the text at the top.
    fn find_anchor(&self) -> Option<Anchor> {
        let session = self.session()?;
        let seen = self.viewport.get();
        let top_of = |position: &Position, page: usize| {
            let caret = session.locate(|_, locator| locator.caret(position, false, page))?;
            let place = self.to_canvas_rect(caret.page, caret.place.bounds());
            Some((place.y - seen.y, place.bottom() - seen.y))
        };
        let focus = session.read(|editor| editor.selection().focus.clone());
        if focus.story == StoryId::BODY {
            if let Some((top, bottom)) = top_of(&focus, self.focus_page.get()) {
                if top >= 0.0 && bottom <= seen.height {
                    return Some(Anchor {
                        position: focus,
                        offset: top,
                    });
                }
            }
        }
        if seen.y < 1.0 {
            return None;
        }
        let at = Point::new(self.middle.get(), seen.y + 2.0);
        let page = self.page_at(at)?;
        let point = self.to_page(page, at);
        let hit = session
            .locate(|_, locator| locator.hit(page, (point.x, point.y.max(0.0)), Reach::Body))?;
        let (offset, _) = top_of(&hit.position, page)?;
        Some(Anchor {
            position: hit.position,
            offset,
        })
    }

    fn restore_anchor(&self) {
        let (Some(anchor), Some(session)) = (self.anchor.borrow_mut().take(), self.session())
        else {
            return;
        };
        self.update_layout();
        let Some(page) = session.page_of(&anchor.position, 0) else {
            return;
        };
        self.update_pages();
        self.update_layout();
        let caret = session.locate(|_, locator| locator.caret(&anchor.position, false, page));
        let Some(caret) = caret else { return };
        let top = self
            .to_canvas_rect(caret.page, caret.place.bounds())
            .position()
            .y;
        if self.view() == WordView::Read {
            self.show_screen(top);
        } else {
            self.show_top(top - anchor.offset);
        }
    }

    /// Scrolls so that a height is at the top.
    fn show_top(&self, top: f64) {
        let seen = self.viewport.get();
        let top = top.max(0.0);
        self.bring_into_view_rect(Rect::new(seen.x.max(0.0), top, 1.0, seen.height.max(1.0)));
    }

    /// Scrolls to the screen that has a height.
    fn show_screen(&self, at: f64) {
        let places = self.places.borrow();
        let page = places.partition_point(|place| place.bottom() <= at);
        let top = places.get(page).or(places.last()).map(|place| place.y);
        drop(places);
        if let Some(top) = top {
            self.show_top(top);
        }
    }

    /// Goes to the next screen or the one before.
    pub fn turn_screen(&self, forward: bool) -> bool {
        let seen = self.viewport.get();
        let bottom = self
            .places
            .borrow()
            .last()
            .map_or(0.0, |last| last.bottom());
        let middle = seen.y + seen.height / 2.0;
        let at = if forward {
            middle + seen.height
        } else {
            middle - seen.height
        };
        if at < 0.0 || at > bottom {
            return false;
        }
        self.show_screen(at);
        true
    }

    /// The first page that is seen, and how many there are beside it, for the view to read in.
    pub fn screen(&self) -> (usize, usize) {
        let seen = self.viewport.get();
        let first = self
            .places
            .borrow()
            .partition_point(|place| place.bottom() <= seen.y + seen.height / 2.0);
        let columns = self
            .session()
            .map_or(1, |session| self.reading_columns(&session));
        (first, columns)
    }

    /// The keys of a document that is only read.
    pub(super) fn read_by_key(&self, e: &KeyEventArgs) -> bool {
        if self.view() != WordView::Read {
            return false;
        }
        let is_back = e.key_modifiers == KeyModifiers::SHIFT;
        if !e.key_modifiers.is_empty() && !(is_back && e.key == Key::Space) {
            return false;
        }
        match e.key {
            Key::Right | Key::Down | Key::PageDown | Key::Enter => self.turn_screen(true),
            Key::Left | Key::Up | Key::PageUp | Key::Back => self.turn_screen(false),
            Key::Space => self.turn_screen(!is_back),
            Key::Home => {
                self.show_screen(0.0);
                true
            }
            Key::End => {
                let last = self.places.borrow().last().map_or(0.0, |place| place.y);
                self.show_screen(last + 1.0);
                true
            }
            Key::Escape => self.set_view(WordView::Print),
            _ => return false,
        };
        true
    }

    /// The color of what is around the text where no paper is seen.
    pub(super) fn ground(&self) -> Option<u32> {
        let session: Rc<WordSession> = self.session()?;
        let options = session.view_options();
        if options.layout.arrangement.has_edges() {
            return None;
        }
        let color = session.layout(|layout, _| layout.ground());
        let [red, green, blue] = color.unwrap_or([0xFF; 3]).map(u32::from);
        Some(0xFF00_0000 | red << 16 | green << 8 | blue)
    }
}
