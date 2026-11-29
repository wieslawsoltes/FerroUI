//! Not upstream (docs/porting/desktop-performance.md, section 9.107): an optional size, rectangle,
//! thickness or measure hold in the bytes of the value itself.

use crate::layout::MeasureHold;
use crate::{Rect, Size, Thickness};
use std::cell::Cell;

/// A value with a state that no present value has: a first coordinate that is not a number. A
/// layoutable element keeps the size it was measured at, the rectangle it was arranged in, the
/// hold of its measure and the thickness of a border rounded for layout this way: a measure at a
/// size that is not a number panics, as does an arrangement in a rectangle that is not one, a
/// hold is made of the sizes of a measure, and a thickness that is not a number is not drawn.
///
/// Public for the controls of the other crates of the framework; not part of the documented API.
#[doc(hidden)]
pub trait Absent: Copy {
    /// The value that stands for none.
    const ABSENT: Self;

    /// Whether the value stands for none.
    fn is_absent(&self) -> bool;
}

impl Absent for Size {
    const ABSENT: Self = Size { width: f64::NAN, height: f64::NAN };

    #[inline]
    fn is_absent(&self) -> bool {
        self.width.is_nan()
    }
}

impl Absent for Rect {
    const ABSENT: Self = Rect { x: f64::NAN, y: f64::NAN, width: f64::NAN, height: f64::NAN };

    #[inline]
    fn is_absent(&self) -> bool {
        self.x.is_nan()
    }
}

impl Absent for Thickness {
    const ABSENT: Self = Thickness { left: f64::NAN, top: f64::NAN, right: f64::NAN, bottom: f64::NAN };

    #[inline]
    fn is_absent(&self) -> bool {
        self.left.is_nan()
    }
}

impl Absent for MeasureHold {
    const ABSENT: Self = MeasureHold { width: (f64::NAN, f64::NAN), height: (f64::NAN, f64::NAN) };

    #[inline]
    fn is_absent(&self) -> bool {
        self.width.0.is_nan()
    }
}

/// A cell of an optional [`Absent`] value: a `Cell<Option<T>>` without the tag, which took eight
/// bytes of each of these values.
#[doc(hidden)]
pub struct AbsentCell<T: Absent>(Cell<T>);

impl<T: Absent> AbsentCell<T> {
    /// A cell that holds nothing.
    pub const fn new() -> Self {
        Self(Cell::new(T::ABSENT))
    }

    /// The value, if the cell holds one.
    #[inline]
    pub fn get(&self) -> Option<T> {
        let value = self.0.get();
        if value.is_absent() { None } else { Some(value) }
    }

    /// Whether the cell holds `value`: one comparison, without asking whether it holds none
    /// first, because the value that stands for none is not equal to any value (its first
    /// coordinate is not a number). What a measure and an arrangement ask on their path that
    /// does nothing.
    #[inline]
    pub fn holds(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        self.0.get() == value
    }

    /// Whether the cell holds a value.
    #[inline]
    pub fn is_some(&self) -> bool {
        !self.0.get().is_absent()
    }

    /// Replaces the value. A value that stands for none leaves the cell holding none.
    #[inline]
    pub fn set(&self, value: Option<T>) {
        self.0.set(value.unwrap_or(T::ABSENT));
    }
}

impl<T: Absent> Default for AbsentCell<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_holds_none_until_a_value_is_set_and_after_none_is_set() {
        let cell = AbsentCell::<Size>::new();
        assert_eq!(cell.get(), None);
        cell.set(Some(Size::new(0.0, f64::INFINITY)));
        assert_eq!(cell.get(), Some(Size::new(0.0, f64::INFINITY)));
        cell.set(None);
        assert_eq!(cell.get(), None);

        let rect = AbsentCell::<Rect>::new();
        rect.set(Some(Rect::new(-1.0, 0.0, 2.0, 3.0)));
        assert_eq!(rect.get(), Some(Rect::new(-1.0, 0.0, 2.0, 3.0)));

        let thickness = AbsentCell::<Thickness>::new();
        thickness.set(Some(Thickness::uniform(1.5)));
        assert_eq!(thickness.get(), Some(Thickness::uniform(1.5)));

        assert!(!cell.is_some() && !cell.holds(Size::ABSENT));
        cell.set(Some(Size::new(1.0, 2.0)));
        assert!(cell.is_some() && cell.holds(Size::new(1.0, 2.0)) && !cell.holds(Size::new(1.0, 3.0)));

        let hold = AbsentCell::<MeasureHold>::new();
        hold.set(Some(MeasureHold::ANY));
        assert_eq!(hold.get(), Some(MeasureHold::ANY));
        assert_eq!(std::mem::size_of::<AbsentCell<Size>>(), std::mem::size_of::<Size>());
        assert_eq!(std::mem::size_of::<AbsentCell<Rect>>(), std::mem::size_of::<Rect>());
        assert_eq!(std::mem::size_of::<AbsentCell<MeasureHold>>(), std::mem::size_of::<MeasureHold>());
    }
}
