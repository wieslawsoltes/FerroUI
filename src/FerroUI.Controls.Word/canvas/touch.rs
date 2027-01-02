//! Fingers on the pages. One scrolls them, as it does elsewhere, so what a mouse does with a press
//! is done when the finger is lifted again. Text is selected with grips at its ends.

use super::overlay::circle;
use super::pointer::{Drag, Keys};
use super::target::Target;
use super::{WordCanvas, WordTool};
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Vector};
use ferroui_word_model::Position;

/// How far a finger may move and still has only tapped.
const TAP: f64 = 10.0;
/// The radius of a grip, and how near to it a finger takes it.
const GRIP: f64 = 7.0;
const REACH: f64 = 24.0;
const EDGE: u32 = 0xFF2B_7CD3;
const FILL: u32 = 0xFFFF_FFFF;

/// A grip at an end of the selected text, or at the caret.
pub(super) struct Grip {
    /// The bottom of the line that it belongs to, in the control.
    pub foot: Point,
    /// The end of the selection that stays; `None` for the caret.
    pub other: Option<Position>,
    /// From the grip to the middle of the line.
    pub to_line: Vector,
}

impl WordCanvas {
    /// The grips, while the last press was one of a finger.
    pub(super) fn grips(&self) -> Vec<Grip> {
        let has_none = !self.is_touched.get()
            || self.is_read_only()
            || self.selected_object().is_some()
            || self.equation().is_some();
        let Some(session) = self.session().filter(|_| !has_none) else {
            return Vec::new();
        };
        let page = self.focus_page.get();
        session.locate(|editor, locator| {
            let selection = editor.selection();
            let range = selection.range();
            let grip = |at: &Position, trailing: bool, other: Option<&Position>| {
                let caret = locator.caret(at, trailing, page)?;
                let (rect, matrix) = (caret.place.rect, caret.place.matrix);
                let on_line = |y: f64| {
                    let at = matrix.transform(Point::new(rect.x, y));
                    self.to_canvas(caret.page, at)
                };
                let (foot, middle) = (on_line(rect.bottom()), on_line(rect.center().y));
                Some(Grip {
                    foot,
                    other: other.cloned(),
                    to_line: Vector::new(middle.x - foot.x, middle.y - foot.y - GRIP),
                })
            };
            if selection.is_caret() {
                return grip(&range.start, selection.trailing, None)
                    .into_iter()
                    .collect();
            }
            let ends = [
                grip(&range.start, false, Some(&range.end)),
                grip(&range.end, true, Some(&range.start)),
            ];
            ends.into_iter().flatten().collect()
        })
    }

    /// The middles of the grips, in the control.
    #[cfg(test)]
    pub(crate) fn grip_places(&self) -> Vec<Point> {
        let grips = self.grips().into_iter();
        grips.map(|grip| grip_place(grip.foot)).collect()
    }

    pub(super) fn draw_grips(&self, context: &mut DrawingContext) {
        for Grip { foot, .. } in self.grips() {
            circle(context, FILL, EDGE, grip_place(foot), GRIP);
        }
    }

    /// A finger goes down. Returns whether it drags something at once; a finger that does not can
    /// scroll the pages.
    pub(super) fn touch(&self, at: Point, clicks: i32, keys: Keys) -> bool {
        let distance = |grip: &Grip| Point::distance(grip_place(grip.foot), at);
        // The second of two taps is for the text, unless it is right at an end of the selection.
        let reach = if clicks > 1 { GRIP + 4.0 } else { REACH };
        let is_near = |grip: &Grip| {
            let is_free = clicks <= 1 || grip.other.is_some();
            is_free && distance(grip) <= reach
        };
        let near = self.grips().into_iter().filter(is_near);
        let grip = near.min_by(|one, other| distance(one).total_cmp(&distance(other)));
        self.is_touched.set(true);
        if let Some(grip) = grip {
            self.start_drag(Drag::Grip {
                other: grip.other,
                to_line: grip.to_line,
            });
            return true;
        }
        let draws = !matches!(
            self.tool(),
            WordTool::Select | WordTool::FormatPainter { .. }
        );
        let drags = draws
            || match self.target_at(at) {
                Target::Handle(_) | Target::ChartHandle(..) => true,
                // What is selected is moved, and other objects only scroll by.
                Target::Object(object) => {
                    let selected = self.selected_object();
                    selected.is_some_and(|selected| selected.position == object.position)
                }
                _ => false,
            };
        if drags {
            self.focus();
            self.press(at, clicks, keys);
        } else {
            self.start_drag(Drag::Touch { start: at, clicks });
        }
        drags
    }

    /// The keys or the mouse are used again, so the grips go.
    pub(super) fn forget_touch(&self) {
        if self.is_touched.replace(false) {
            self.overlay.invalidate_visual();
        }
    }

    /// A finger is lifted without having scrolled.
    pub(super) fn lift(&self, (start, clicks): (Point, i32), at: Point, keys: Keys) {
        self.cancel_drag();
        if Point::distance(start, at) > TAP {
            return;
        }
        self.focus();
        self.press(start, clicks, keys);
        self.release(start, keys);
        self.update_caret(false);
    }

    /// A finger stays at its place: the word there is selected, and the menu opens.
    pub(super) fn hold(&self) -> bool {
        let start = match &*self.drag.borrow() {
            Drag::Touch { start, .. } => *start,
            _ => return false,
        };
        self.cancel_drag();
        self.focus();
        if let Target::Text(_, hit) = self.target_at(start) {
            if hit.character.is_some() && !self.is_in_selection(&hit.position) {
                self.press(start, 2, Keys::default());
                self.release(start, Keys::default());
            }
        }
        self.press_right(start);
        true
    }

    /// Moves an end of the selection, or the caret, with its grip.
    pub(super) fn drag_grip(&self, other: Option<&Position>, at: Point) {
        let Some((_, hit)) = self.text_at(at) else {
            return;
        };
        match other {
            None => self.select_to(hit.position, hit.trailing, false),
            // The selection never gets empty, as its grips would become one.
            Some(other) if *other == hit.position || other.story != hit.position.story => {}
            Some(other) => self.select_between(other, &hit),
        }
    }
}

fn grip_place(foot: Point) -> Point {
    Point::new(foot.x, foot.y + GRIP)
}
