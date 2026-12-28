//! The cell of the framework for a value that is borrowed while the program runs.
//!
//! [`RefCell`] is the one of the standard library in all it does. What differs is a borrow that fails, which is a fault of the program: there
//! the standard library tells the position of the borrow, so each place that borrows has 24 bytes for its position and three instructions
//! to load it, also where the borrow is in a function that is inlined or made for many types. Here all places call one function without
//! arguments. The process that ends has its stack in the report of the system. A build with debug assertions tells the position too.
//!
//! It is for the code of the framework that is copied often: generic functions and small ones that are inlined (docs/binary-size.md, section
//! 4.40). A cell of a public function or field stays the one of the standard library.

use std::cell::{BorrowError, BorrowMutError};
use std::fmt;

pub use std::cell::{Ref, RefMut};

/// A `std::cell::RefCell` that does not keep the positions of its borrows (see the [module](self)).
#[derive(Default)]
#[repr(transparent)]
pub struct RefCell<T: ?Sized>(std::cell::RefCell<T>);

impl<T> RefCell<T> {
    #[inline]
    pub const fn new(value: T) -> Self {
        Self(std::cell::RefCell::new(value))
    }

    #[inline]
    pub fn into_inner(self) -> T {
        self.0.into_inner()
    }

    /// Puts a value into the cell and gives the one before.
    ///
    /// # Panics
    /// When the value is borrowed.
    #[inline]
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn replace(&self, value: T) -> T {
        std::mem::replace(&mut *self.borrow_mut(), value)
    }

    /// Gives the value and leaves the default one.
    ///
    /// # Panics
    /// When the value is borrowed.
    #[inline]
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn take(&self) -> T
    where
        T: Default,
    {
        self.replace(T::default())
    }
}

impl<T: ?Sized> RefCell<T> {
    /// Borrows the value.
    ///
    /// # Panics
    /// When the value is borrowed to be changed.
    #[inline]
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn borrow(&self) -> Ref<'_, T> {
        match self.0.try_borrow() {
            Ok(value) => value,
            Err(_) => already_mutably_borrowed(),
        }
    }

    /// Borrows the value to change it.
    ///
    /// # Panics
    /// When the value is borrowed.
    #[inline]
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn borrow_mut(&self) -> RefMut<'_, T> {
        match self.0.try_borrow_mut() {
            Ok(value) => value,
            Err(_) => already_borrowed(),
        }
    }

    #[inline]
    pub fn try_borrow(&self) -> Result<Ref<'_, T>, BorrowError> {
        self.0.try_borrow()
    }

    #[inline]
    pub fn try_borrow_mut(&self) -> Result<RefMut<'_, T>, BorrowMutError> {
        self.0.try_borrow_mut()
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut T {
        self.0.as_ptr()
    }
}

impl<T: Clone> Clone for RefCell<T> {
    #[inline]
    #[cfg_attr(debug_assertions, track_caller)]
    fn clone(&self) -> Self {
        Self::new(self.borrow().clone())
    }
}

impl<T: ?Sized + PartialEq> PartialEq for RefCell<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        *self.borrow() == *other.borrow()
    }
}

impl<T> From<T> for RefCell<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RefCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cold]
#[inline(never)]
#[cfg_attr(debug_assertions, track_caller)]
fn already_mutably_borrowed() -> ! {
    panic!("already mutably borrowed: a value was read while it was being changed")
}

#[cold]
#[inline(never)]
#[cfg_attr(debug_assertions, track_caller)]
fn already_borrowed() -> ! {
    panic!("already borrowed: a value was changed while it was being read or changed")
}

/// The value of an option that has one unless the program is at fault, as `Option::expect` gives it, for a place that is copied often: in a
/// generic function, or in one that is inlined. A copy of the place has the call of a function without arguments; the text and the position,
/// which are those of the place, are there once.
#[macro_export]
macro_rules! expected {
    ($value:expr, $text:literal) => {
        match $value {
            ::core::option::Option::Some(value) => value,
            ::core::option::Option::None => {
                #[cold]
                #[inline(never)]
                fn fault() -> ! {
                    ::core::panic!($text)
                }
                fault()
            }
        }
    };
}

#[cfg(test)]
#[path = "tests/cell_tests.rs"]
mod tests;
