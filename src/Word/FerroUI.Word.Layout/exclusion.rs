//! Floating objects as the room that text leaves out.

use ferroui_word_model::WrapSide;
use smallvec::SmallVec;
use std::rc::Rc;

/// A gap narrower than this beside an object gets no text.
const NARROW: f64 = 48.0;

/// What a floating object is known by while a page is laid out again and again: the address of
/// its paragraph and its offset there.
pub(crate) type FloatKey = (usize, u32);

/// The room of a floating object, with the distance of the text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Exclusion {
    pub key: FloatKey,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    /// Absent for an object with no text beside it.
    pub side: Option<WrapSide>,
    /// The corners of the contour that the text follows.
    pub contour: Option<Rc<Vec<(f64, f64)>>>,
}

impl Exclusion {
    pub fn is_near(&self, other: &Self) -> bool {
        let near = |one: f64, other: f64| (one - other).abs() < 0.5;
        near(self.left, other.left)
            && near(self.top, other.top)
            && near(self.right, other.right)
            && near(self.bottom, other.bottom)
    }

    /// What the object takes between two heights.
    fn span(&self, top: f64, bottom: f64) -> Option<(f64, f64)> {
        if self.top >= bottom || self.bottom <= top {
            return None;
        }
        let Some(contour) = &self.contour else {
            return Some((self.left, self.right));
        };
        let (mut left, mut right) = (f64::MAX, f64::MIN);
        let mut meet = |x: f64| {
            left = left.min(x);
            right = right.max(x);
        };
        for (index, &(x, y)) in contour.iter().enumerate() {
            let (next_x, next_y) = contour[(index + 1) % contour.len()];
            if y >= top && y <= bottom {
                meet(x);
            }
            for edge in [top, bottom] {
                if (y < edge) != (next_y < edge) {
                    meet(x + (next_x - x) * (edge - y) / (next_y - y));
                }
            }
        }
        (left <= right).then_some((left, right))
    }
}

/// The floating objects of a page or a cell.
#[derive(Clone, Debug, Default)]
pub(crate) struct Exclusions(pub Vec<Exclusion>);

impl Exclusions {
    /// Whether an object is in a column somewhere below a height.
    pub fn reach_below(&self, top: f64, left: f64, right: f64) -> bool {
        self.0
            .iter()
            .any(|object| object.bottom > top && object.left < right && object.right > left)
    }

    /// The gaps between the objects for a line, from left to right.
    pub fn gaps(&self, top: f64, bottom: f64, left: f64, right: f64) -> SmallVec<[(f64, f64); 4]> {
        let mut gaps: SmallVec<[(f64, f64); 4]> = SmallVec::new();
        gaps.push((left, right));
        for object in &self.0 {
            let Some((from, to)) = object.span(top, bottom) else {
                continue;
            };
            if from >= right || to <= left {
                continue;
            }
            let (from, to) = match object.side {
                None => (f64::MIN, f64::MAX),
                Some(WrapSide::Both) => (from, to),
                Some(WrapSide::Left) => (from, f64::MAX),
                Some(WrapSide::Right) => (f64::MIN, to),
                Some(WrapSide::Largest) if from - left >= right - to => (from, f64::MAX),
                Some(WrapSide::Largest) => (f64::MIN, to),
            };
            let mut rest: SmallVec<[(f64, f64); 4]> = SmallVec::new();
            for (start, end) in gaps {
                if to <= start || from >= end {
                    rest.push((start, end));
                    continue;
                }
                if from > start {
                    rest.push((start, from));
                }
                if to < end {
                    rest.push((to, end));
                }
            }
            gaps = rest;
        }
        let whole = right - left;
        gaps.retain(|(from, to)| *to - *from >= NARROW.min(whole - 0.01));
        gaps
    }

    /// The lowest place below `top` at which an object ends.
    pub fn next_bottom(&self, top: f64, left: f64, right: f64) -> Option<f64> {
        self.below(top, left, right).reduce(f64::min)
    }

    /// Where the objects beside a line at `top` end.
    pub fn last_bottom(&self, top: f64, left: f64, right: f64) -> Option<f64> {
        let beside = self.0.iter().filter(|object| {
            object.top <= top + 1.0
                && object.bottom > top + 0.01
                && object.left < right
                && object.right > left
        });
        beside.map(|object| object.bottom).reduce(f64::max)
    }

    fn below(&self, top: f64, left: f64, right: f64) -> impl Iterator<Item = f64> + '_ {
        self.0
            .iter()
            .filter(move |object| {
                object.bottom > top + 0.01 && object.left < right && object.right > left
            })
            .map(|object| object.bottom)
    }
}
