//! Two views of one document, one above the other: each has its own place in the document, and
//! both have the same text, the same selection and the same zoom.
//!
//! One of them is where the user works. It follows the caret, and the commands, the rulers and
//! the panes are for it. The other one stays where it is.

use crate::canvas::{WordCanvas, WordTool};
use crate::edge::edge;
use crate::word_editor::WordEditor;
use ferroui_base::controls::NameScopeRef;
use ferroui_base::input::{InputElement, StandardCursorType};
use ferroui_base::{Point, Rect, Ref, Vector};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::Thumb;
use ferroui_controls::{Border, Control, Grid, RowDefinitions, ScrollViewer};
use std::cell::{Cell, OnceCell};

/// A view that is not higher than this after the edge was moved is not wanted.
const LEAST_HEIGHT: f64 = 48.0;

/// The parts of the template for the second view.
#[derive(Default)]
pub(crate) struct SplitParts {
    /// The rows of both views and of the edge between them.
    views: Option<Ref<Grid>>,
    edge: Option<Ref<Border>>,
    viewer: Option<Ref<ScrollViewer>>,
}

/// The second view.
pub(crate) struct Split {
    /// It is made when it is first needed.
    canvas: OnceCell<Ref<WordCanvas>>,
    is_open: Cell<bool>,
    /// The user works in the second view.
    is_below: Cell<bool>,
    /// The part of the height that the first view has.
    share: Cell<f64>,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            canvas: OnceCell::new(),
            is_open: Cell::new(false),
            is_below: Cell::new(false),
            share: Cell::new(0.5),
        }
    }
}

impl SplitParts {
    pub fn find(scope: &NameScopeRef) -> Self {
        Self {
            views: scope.find_as::<Grid>("PART_Views"),
            edge: scope.find_as::<Border>("PART_SplitEdge"),
            viewer: scope.find_as::<ScrollViewer>("PART_SecondScrollViewer"),
        }
    }

    pub fn viewer(&self) -> Option<&Ref<ScrollViewer>> {
        self.viewer.as_ref()
    }

    /// Takes out what another template is going to have.
    pub fn clear(&self) {
        if let Some(viewer) = &self.viewer {
            viewer.set_content(None);
        }
        if let Some(edge) = &self.edge {
            edge.set_child(None);
        }
    }

    fn is_complete(&self) -> bool {
        self.views.is_some() && self.viewer.is_some()
    }
}

impl WordEditor {
    /// Whether the document is seen in two views, one above the other.
    pub fn is_split(&self) -> bool {
        self.split().is_open.get()
    }

    /// Shows the document in two views, or in one again: that where the user worked. The screens
    /// for reading are not split.
    pub fn set_is_split(&self, value: bool) {
        if value == self.is_split() || value && !self.can_split() {
            return;
        }
        if value {
            self.open_split();
        } else {
            self.close_split();
        }
        self.raise_status();
    }

    /// Whether the template has a place for a second view, and the document one that can be split.
    pub(crate) fn can_split(&self) -> bool {
        let has_place = self.split_parts(SplitParts::is_complete);
        has_place && self.first_canvas().view() != crate::WordView::Read
    }

    /// The view that the user does not work in.
    fn other_canvas(&self) -> Option<&Ref<WordCanvas>> {
        let split = self.split();
        match (split.is_open.get(), split.is_below.get()) {
            (false, _) => None,
            (true, true) => Some(self.first_canvas()),
            (true, false) => split.canvas.get(),
        }
    }

    /// The second view, while the user works there.
    pub(crate) fn lower_canvas(&self) -> Option<&Ref<WordCanvas>> {
        let split = self.split();
        let canvas = split.canvas.get();
        canvas.filter(|_| split.is_open.get() && split.is_below.get())
    }

    /// Both views, or the one there is.
    pub(crate) fn canvases(&self) -> impl Iterator<Item = &Ref<WordCanvas>> {
        let second = self.split().canvas.get();
        let second = second.filter(|_| self.is_split());
        std::iter::once(self.first_canvas()).chain(second)
    }

    /// The scrolling areas of both views.
    pub(crate) fn viewers(&self) -> impl Iterator<Item = (&Ref<WordCanvas>, Ref<ScrollViewer>)> {
        let second = self.split_parts(|parts| parts.viewer.clone());
        let viewers = [self.first_viewer(), second];
        let pairs = self.canvases().zip(viewers);
        pairs.filter_map(|(canvas, viewer)| Some((canvas, viewer?)))
    }

    /// The view that a point of the editor is in, with the point in its pages.
    pub(crate) fn canvas_at(&self, point: Point) -> Option<(&Ref<WordCanvas>, Point)> {
        self.viewers().find_map(|(canvas, viewer)| {
            let at = self.translate_point(point, &viewer)?;
            let area = Rect::from_size(viewer.bounds().size());
            let is_here = area.contains(at);
            let at = self.translate_point(point, canvas)?;
            is_here.then_some((canvas, at))
        })
    }

    fn open_split(&self) {
        let split = self.split();
        let offset = self.scroll_viewer().map(|viewer| viewer.offset());
        split.is_open.set(true);
        split.share.set(0.5);
        let canvas = split.canvas.get_or_init(|| {
            let canvas = WordCanvas::new();
            self.connect_canvas(&canvas);
            canvas
        });
        canvas.set_is_aside(true);
        canvas.set_zoom(self.zoom_factor(), false);
        canvas.set_is_read_only(self.is_read_only());
        canvas.set_session(self.session().as_ref());
        self.place_split();
        // Together they show what was seen before.
        let second = self.split_parts(|parts| parts.viewer.clone());
        self.update_layout();
        let first = self.first_viewer().map_or(0.0, |view| view.bounds().height);
        if let (Some(viewer), Some(offset)) = (second, offset) {
            viewer.set_offset(Vector::new(offset.x, offset.y + first));
        }
    }

    fn close_split(&self) {
        let split = self.split();
        let lower = self.lower_canvas().cloned();
        let kept = self.scroll_viewer().map(|viewer| viewer.offset());
        let had_focus = lower.as_ref().is_some_and(|canvas| canvas.is_focused());
        self.work_in(false);
        split.is_open.set(false);
        if let Some(canvas) = split.canvas.get() {
            canvas.set_session(None);
        }
        self.place_split();
        if lower.is_some() {
            self.update_layout();
            if let (Some(viewer), Some(offset)) = (self.first_viewer(), kept) {
                viewer.set_offset(offset);
            }
        }
        if had_focus {
            self.first_canvas().focus();
        }
    }

    /// Puts the second view into the template, or takes it out.
    pub(crate) fn place_split(&self) {
        let split = self.split();
        let is_open = split.is_open.get();
        self.split_parts(|parts| {
            if let Some(edge) = &parts.edge {
                if edge.child().is_none() {
                    edge.set_child(Some(self.make_edge().upcast()));
                }
                edge.set_is_visible(is_open);
            }
            if let Some(viewer) = &parts.viewer {
                let canvas = split.canvas.get().filter(|_| is_open);
                viewer.set_content(canvas.map(Control::boxed));
                viewer.set_is_visible(is_open);
            }
        });
        self.size_split();
    }

    fn size_split(&self) {
        let split = self.split();
        let Some(views) = self.split_parts(|parts| parts.views.clone()) else {
            return;
        };
        let (first, second) = match split.is_open.get() {
            true => (split.share.get(), 1.0 - split.share.get()),
            false => (1.0, 0.0),
        };
        let rows = format!("{first}*,Auto,{second}*");
        views.set_row_definitions(RowDefinitions::parse(&rows).unwrap_or_default());
    }

    /// What is taken to move the edge. A double click lets the second view go.
    fn make_edge(&self) -> Ref<Thumb> {
        let edge = edge(StandardCursorType::SizeNorthSouth);
        AutomationProperties::set_name(&edge, Some("Split"));
        let weak = self.to_ref().downgrade();
        edge.drag_delta(move |_, e| {
            if let Some(this) = weak.upgrade() {
                this.move_edge(e.vector.y);
            }
        });
        let weak = self.to_ref().downgrade();
        edge.drag_completed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.leave_edge();
            }
        });
        let weak = self.to_ref().downgrade();
        edge.add_handler(InputElement::double_tapped_event(), move |_, e| {
            if let Some(this) = weak.upgrade() {
                this.set_is_split(false);
                e.set_handled(true);
            }
        });
        edge
    }

    fn heights(&self) -> Option<[f64; 2]> {
        let mut heights = self.viewers().map(|(_, viewer)| viewer.bounds().height);
        Some([heights.next()?, heights.next()?])
    }

    fn move_edge(&self, by: f64) {
        let Some([first, second]) = self.heights().filter(|[a, b]| a + b > 0.0) else {
            return;
        };
        let share = (first + by) / (first + second);
        self.split().share.set(share.clamp(0.0, 1.0));
        self.size_split();
    }

    /// An edge at the top or at the bottom leaves one view: the large one.
    fn leave_edge(&self) {
        self.update_layout();
        let Some([first, second]) = self.heights() else {
            return;
        };
        if first < LEAST_HEIGHT || second < LEAST_HEIGHT {
            self.work_in(first < second);
            self.set_is_split(false);
        }
    }

    /// The user goes on in the first or in the second view.
    pub(crate) fn work_in(&self, is_below: bool) {
        let split = self.split();
        if split.is_below.get() == is_below || !split.is_open.get() {
            return;
        }
        let Some(new) = self.other_canvas().cloned() else {
            return;
        };
        let old = self.canvas().clone();
        split.is_below.set(is_below);
        // What the user has in hand goes along.
        new.take_pens(&old);
        let tool = old.tool();
        old.set_is_aside(true);
        old.set_tool(WordTool::Select);
        new.set_is_aside(false);
        new.set_tool(tool);
        self.hide_mini_bar();
        self.invalidate_rulers();
        self.raise_status();
    }

    /// Notes which view the user works in.
    pub(crate) fn canvas_got_focus(&self, canvas: &WordCanvas) {
        let second = self.split().canvas.get();
        let is_below = second.is_some_and(|second| std::ptr::eq::<WordCanvas>(&**second, canvas));
        self.work_in(is_below);
    }

    /// Whether what a view tells is about the one that the user works in.
    pub(crate) fn is_current(&self, canvas: &WordCanvas) -> bool {
        std::ptr::eq::<WordCanvas>(&**self.canvas(), canvas)
    }

    /// Moves the focus from a view or a pane to the next one of them.
    pub(crate) fn focus_next(&self) -> bool {
        let canvases: Vec<Ref<WordCanvas>> = self.canvases().cloned().collect();
        let panes = self.open_panes();
        let count = canvases.len() + panes.len();
        let in_pane = panes
            .iter()
            .position(|pane| pane.view.is_keyboard_focus_within());
        let now = match in_pane {
            Some(index) => canvases.len() + index,
            None => usize::from(self.split().is_below.get() && self.is_split()),
        };
        let next = (now + 1) % count;
        if count < 2 {
            return false;
        }
        match canvases.get(next) {
            Some(canvas) => {
                canvas.focus();
            }
            None => panes[next - canvases.len()].focus(),
        }
        true
    }
}
