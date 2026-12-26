//! What an adorner follows: a visual of the visual tree, which may have no composition visual of its own
//! (docs/porting/desktop-performance.md, section 9.r8-frame-15).

use super::server::ServerPropertyValue;
use super::transport::{BatchValue, BatchValueReader};
use crate::{Rect, Ref, Vector, Visual, WeakRef};
use rustc_hash::{FxHashMap, FxHashSet};

/// Where in the adorned visual of a composition visual that what it follows is.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AdornedPlace {
    /// It is the adorned visual itself.
    #[default]
    Itself,
    /// It has no composition visual, and the adorned visual shows it: with its corner at `corner`, and cut by the visuals between the
    /// two that clip to their bounds, which have none either, to `seen`.
    Within { corner: Vector, seen: Option<Rect> },
    /// It is in no tree, and the adorner is not shown.
    Nowhere,
}

impl BatchValue for AdornedPlace {
    fn write_to(&self, out: &mut Vec<u8>) {
        match self {
            AdornedPlace::Itself => 0u8.write_to(out),
            AdornedPlace::Within { corner, seen } => {
                1u8.write_to(out);
                corner.write_to(out);
                seen.write_to(out);
            }
            AdornedPlace::Nowhere => 2u8.write_to(out),
        }
    }

    fn read_from(input: &mut BatchValueReader<'_>) -> Self {
        match u8::read_from(input) {
            0 => AdornedPlace::Itself,
            1 => AdornedPlace::Within { corner: Vector::read_from(input), seen: Option::read_from(input) },
            2 => AdornedPlace::Nowhere,
            value => panic!("the batch value stream holds {value}, which is no place of an adorned visual"),
        }
    }
}

impl ServerPropertyValue for AdornedPlace {
    fn differs(&self, other: &Self) -> bool {
        self != other
    }
}

/// The adorners in the tree of a renderer, each with the visual it follows. Where that is is looked at at the end of the update passes of a
/// frame in which something changed it: a visual that came or left, moved, clips otherwise or got a composition visual.
#[derive(Default)]
pub(crate) struct Adorners {
    /// By the address of the adorner.
    followed: FxHashMap<usize, (WeakRef<Visual>, WeakRef<Visual>)>,
    /// The addresses of the visuals that are followed, and of some that were.
    adorned: FxHashSet<usize>,
    moved: bool,
}

impl Adorners {
    fn key(visual: &Visual) -> usize {
        visual as *const Visual as usize
    }

    /// `adorner` follows `adorned` from here on, or none; `is_placed` says whether it is shown over it already.
    pub(crate) fn follow(&mut self, adorner: &Visual, adorned: Option<&Visual>, is_placed: bool) {
        match adorned {
            Some(adorned) => {
                let pair = (adorner.to_ref().downgrade(), adorned.to_ref().downgrade());
                self.followed.insert(Self::key(adorner), pair);
                self.adorned.insert(Self::key(adorned));
                self.moved |= !is_placed;
            }
            None => {
                self.followed.remove(&Self::key(adorner));
            }
        }
    }

    /// What `adorner` follows.
    pub(crate) fn adorned_by(&self, adorner: &Visual) -> Option<Ref<Visual>> {
        self.followed.get(&Self::key(adorner))?.1.upgrade()
    }

    /// An update pass looks at `visual`, which may be there anew or not any more, moved, or changed what it clips.
    #[inline]
    pub(crate) fn look_at(&mut self, visual: &Visual) {
        if !self.moved && !self.followed.is_empty() {
            self.moved = visual.moves_places_below() || self.adorned.contains(&Self::key(visual));
        }
    }

    /// `visual` got a composition visual: what is followed may be shown by that one now. Whether it is.
    pub(crate) fn is_shown_apart(&mut self, visual: &Visual) -> bool {
        let is_shown = !self.followed.is_empty()
            && (visual.is_between_composition_visuals() || self.adorned.contains(&Self::key(visual)));
        self.moved |= is_shown;
        is_shown
    }

    /// The adorners to place, each with what it follows.
    pub(crate) fn take_moved(&mut self) -> Vec<(Ref<Visual>, Option<Ref<Visual>>)> {
        if !std::mem::take(&mut self.moved) {
            return Vec::new();
        }
        self.followed.retain(|_, (adorner, _)| adorner.is_alive());
        let adorned = self.followed.values().filter_map(|(_, adorned)| adorned.upgrade());
        self.adorned = adorned.map(|adorned| Self::key(&adorned)).collect();
        self.followed.values().filter_map(|(adorner, adorned)| Some((adorner.upgrade()?, adorned.upgrade()))).collect()
    }
}
