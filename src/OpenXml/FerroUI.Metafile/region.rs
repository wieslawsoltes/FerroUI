//! Regions: where is drawn. Rectangles are combined here; everything else is kept as an expression
//! that the render backend works out.

use crate::operation::{Stroke, Text};
use crate::outline::{place, Outline};
use ferroui_geometry::{Matrix, Point, Rect};
use std::rc::Rc;

/// How two regions become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Intersect,
    Union,
    Xor,
    /// The first one without the second one.
    Exclude,
}

/// A part of the picture.
#[derive(Clone, Debug)]
pub enum Region {
    /// Everywhere.
    All,
    /// Rectangles that do not overlap; nowhere when there are none.
    Rects(Vec<Rect>),
    Outline(Rc<Outline>),
    /// What a pen covers along an outline.
    Stroke(Rc<Outline>, Rc<Stroke>),
    /// The letters of some texts.
    Texts(Rc<Vec<Text>>),
    Combined {
        how: Combine,
        first: Rc<Region>,
        second: Rc<Region>,
        /// The number of regions in it.
        size: u32,
    },
}

/// The most regions in an expression. What goes beyond is taken as its box.
const MOST_PARTS: u32 = 128;
/// The most rectangles of a region.
const MOST_RECTS: usize = 20_000;

/// What the combinations of a file may still cost, in pairs of rectangles.
#[derive(Debug)]
pub(crate) struct Effort(pub u64);

impl Default for Effort {
    fn default() -> Self {
        Self(4_000_000)
    }
}

impl Effort {
    pub fn spend(&mut self, pairs: usize) -> bool {
        let pairs = pairs as u64;
        let has = self.0 >= pairs;
        if has {
            self.0 -= pairs;
        }
        has
    }
}

/// The common part, `None` when there is none.
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (left, top) = (a.x.max(b.x), a.y.max(b.y));
    let (right, bottom) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
    (left < right && top < bottom).then(|| Rect::new(left, top, right - left, bottom - top))
}

/// Adds what is left of `a` without `hole` to `out`.
fn subtract(a: Rect, hole: Rect, out: &mut Vec<Rect>) {
    let Some(hole) = overlap(a, hole) else {
        return out.push(a);
    };
    let mut add = |left: f64, top: f64, right: f64, bottom: f64| {
        if left < right && top < bottom {
            out.push(Rect::new(left, top, right - left, bottom - top));
        }
    };
    add(a.x, a.y, a.right(), hole.y);
    add(a.x, hole.y, hole.x, hole.bottom());
    add(hole.right(), hole.y, a.right(), hole.bottom());
    add(a.x, hole.bottom(), a.right(), a.bottom());
}

fn without(first: &[Rect], second: &[Rect], effort: &mut Effort) -> Vec<Rect> {
    let mut left = first.to_vec();
    for hole in second {
        if !effort.spend(left.len()) {
            break;
        }
        let mut next = Vec::with_capacity(left.len() + 3);
        left.iter()
            .for_each(|rect| subtract(*rect, *hole, &mut next));
        left = next;
        if left.len() > MOST_RECTS {
            break;
        }
    }
    left
}

const EVERYTHING: Rect = Rect::new(-1e7, -1e7, 2e7, 2e7);

impl Region {
    pub fn empty() -> Self {
        Region::Rects(Vec::new())
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Region::All)
    }

    /// Whether nothing is in the region.
    pub fn is_empty(&self) -> bool {
        match self {
            Region::Rects(rects) => rects.is_empty(),
            Region::Outline(outline) => outline.is_empty(),
            Region::Texts(texts) => texts.is_empty(),
            _ => false,
        }
    }

    pub fn of_rect(rect: Rect) -> Self {
        Region::Rects(if rect.width > 0.0 && rect.height > 0.0 {
            vec![rect]
        } else {
            Vec::new()
        })
    }

    /// The inside of an outline.
    pub fn of_outline(outline: Outline) -> Self {
        match outline.as_rect() {
            Some(rect) => Self::of_rect(rect),
            None => Region::Outline(Rc::new(outline)),
        }
    }

    /// Rectangles through a matrix. They do not overlap.
    pub(crate) fn of_rects(rects: &[Rect], matrix: Matrix) -> Self {
        let is_level = |matrix: Matrix| {
            (matrix.m12 == 0.0 && matrix.m21 == 0.0) || (matrix.m11 == 0.0 && matrix.m22 == 0.0)
        };
        if is_level(matrix) {
            let moved = rects.iter().take(MOST_RECTS).filter_map(|rect| {
                let (a, b) = (
                    place(rect.position(), matrix),
                    place(rect.bottom_right(), matrix),
                );
                let rect = Rect::new(
                    a.x.min(b.x),
                    a.y.min(b.y),
                    (a.x - b.x).abs(),
                    (a.y - b.y).abs(),
                );
                (rect.width > 0.0 && rect.height > 0.0).then_some(rect)
            });
            return Region::Rects(moved.collect());
        }
        let mut outline = Outline::new();
        for rect in rects.iter().take(MOST_RECTS) {
            outline.append(&Outline::of_rect(*rect));
        }
        Region::Outline(Rc::new(outline.transformed(matrix)))
    }

    /// The number of lines and curves of the outlines in it.
    fn complexity(&self) -> usize {
        match self {
            Region::All => 1,
            Region::Rects(rects) => rects.len() * 4,
            Region::Outline(outline) => outline.commands.len(),
            Region::Stroke(outline, _) => outline.commands.len() * 8,
            Region::Texts(texts) => texts.iter().map(|text| text.units.len() * 30).sum(),
            Region::Combined { first, second, .. } => first.complexity() + second.complexity(),
        }
    }

    fn size(&self) -> u32 {
        match self {
            Region::Combined { size, .. } => *size,
            _ => 1,
        }
    }

    /// The box around the region. `None` when it goes everywhere.
    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Region::All => None,
            Region::Rects(rects) => Some(
                rects
                    .iter()
                    .copied()
                    .reduce(|a, b| a.union(b))
                    .unwrap_or_default(),
            ),
            Region::Outline(outline) => Some(outline.bounds().unwrap_or_default()),
            Region::Stroke(outline, stroke) => {
                Some(outline.bounds().unwrap_or_default().inflate(stroke.width))
            }
            Region::Texts(_) => None,
            Region::Combined {
                how, first, second, ..
            } => match (how, first.bounds(), second.bounds()) {
                (Combine::Intersect, Some(a), Some(b)) => Some(overlap(a, b).unwrap_or_default()),
                (Combine::Intersect, a, b) => a.or(b),
                (Combine::Exclude, a, _) => a,
                (_, Some(a), Some(b)) => Some(a.union(b)),
                _ => None,
            },
        }
    }

    /// The region with another one.
    pub(crate) fn combine(
        self: &Rc<Self>,
        how: Combine,
        other: Region,
        effort: &mut Effort,
    ) -> Rc<Self> {
        let count = |region: &Region| {
            if let Region::Rects(rects) = region {
                rects.len()
            } else {
                1
            }
        };
        if !effort.spend(count(self) + count(&other)) {
            return self.roughly(how, &other);
        }
        let everywhere = [EVERYTHING];
        let as_rects = |region: &Region| match region {
            Region::All => Some(everywhere.to_vec()),
            Region::Rects(rects) => Some(rects.clone()),
            _ => None,
        };
        match (how, &**self, &other) {
            (Combine::Intersect, Region::All, _) => return Rc::new(other),
            (Combine::Intersect, _, Region::All) | (Combine::Union, Region::All, _) => {
                return Rc::clone(self)
            }
            (Combine::Union, _, Region::All) => return Rc::new(Region::All),
            (Combine::Exclude, _, Region::All) => return Rc::new(Region::empty()),
            (Combine::Intersect | Combine::Exclude, first, _) if first.is_empty() => {
                return Rc::clone(self)
            }
            (Combine::Intersect, _, second) if second.is_empty() => return Rc::new(other),
            (Combine::Union | Combine::Xor | Combine::Exclude, _, second) if second.is_empty() => {
                return Rc::clone(self);
            }
            (Combine::Union | Combine::Xor, first, _) if first.is_empty() => return Rc::new(other),
            _ => {}
        }
        if let (Some(first), Some(second)) = (as_rects(self), as_rects(&other)) {
            let rects = match how {
                Combine::Intersect => {
                    if !effort.spend(first.len() * second.len()) {
                        return self.roughly(how, &other);
                    }
                    first
                        .iter()
                        .flat_map(|a| second.iter().filter_map(|b| overlap(*a, *b)))
                        .take(MOST_RECTS)
                        .collect()
                }
                Combine::Exclude => without(&first, &second, effort),
                Combine::Union => [without(&first, &second, effort), second].concat(),
                Combine::Xor => [
                    without(&first, &second, effort),
                    without(&second, &first, effort),
                ]
                .concat(),
            };
            return Rc::new(Region::Rects(rects));
        }
        let size = self.size() + other.size() + 1;
        // Clips that come together are no work, and the others may look at each pair of lines.
        let lines = if how == Combine::Intersect {
            0
        } else {
            self.complexity().saturating_add(other.complexity())
        };
        let cost = (size as usize * 1000).saturating_add(lines.saturating_mul(lines) / 8);
        if size > MOST_PARTS || !effort.spend(cost) {
            return self.roughly(how, &other);
        }
        Rc::new(Region::Combined {
            how,
            first: Rc::clone(self),
            second: Rc::new(other),
            size,
        })
    }

    /// A combination by the boxes of the regions.
    fn roughly(self: &Rc<Self>, how: Combine, other: &Region) -> Rc<Self> {
        let all = |bounds: Option<Rect>| bounds.unwrap_or(EVERYTHING);
        let (first, second) = (all(self.bounds()), all(other.bounds()));
        match how {
            Combine::Exclude => Rc::clone(self),
            Combine::Intersect => {
                Rc::new(overlap(first, second).map_or(Region::empty(), Region::of_rect))
            }
            Combine::Union | Combine::Xor => Rc::new(Region::of_rect(first.union(second))),
        }
    }

    /// The region moved by some distance.
    pub(crate) fn moved(self: &Rc<Self>, by: Point, effort: &mut Effort) -> Rc<Self> {
        let parts = match &**self {
            Region::Rects(rects) => rects.len(),
            Region::Outline(outline) | Region::Stroke(outline, _) => outline.commands.len(),
            Region::Texts(texts) => texts.len() * 100,
            _ => 1,
        };
        if by == Point::default() || !effort.spend(parts) {
            return Rc::clone(self);
        }
        let matrix = Matrix::create_translation(by.x, by.y);
        Rc::new(match &**self {
            Region::All => return Rc::clone(self),
            Region::Rects(rects) => Region::of_rects(rects, matrix),
            Region::Outline(outline) => Region::Outline(Rc::new(outline.transformed(matrix))),
            Region::Stroke(outline, stroke) => {
                Region::Stroke(Rc::new(outline.transformed(matrix)), Rc::clone(stroke))
            }
            Region::Texts(texts) => {
                let texts = texts.iter().map(|text| Text {
                    matrix: text.matrix * matrix,
                    ..text.clone()
                });
                Region::Texts(Rc::new(texts.collect()))
            }
            Region::Combined {
                how,
                first,
                second,
                size,
            } => Region::Combined {
                how: *how,
                first: first.moved(by, effort),
                second: second.moved(by, effort),
                size: *size,
            },
        })
    }
}
