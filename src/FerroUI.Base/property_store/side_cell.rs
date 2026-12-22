//! The word of a store for what few objects have: the rare part of the store, the state that the styles of the object
//! give it, or both. An object with a state alone needs no rare part: the word is the state then, marked by its lowest
//! bit, and the state moves into the rare part when that is made. A reader of the memory of the object (`StoreLayout`)
//! sees a word that is not null in each of the cases.

use super::ValueStoreRareExt;
use crate::styling::engine::{StateRef, StyleState};
use std::cell::Cell;
use std::marker::PhantomData;

const IS_STATE: usize = 1;
const _: () = assert!(std::mem::align_of::<StyleState>() > IS_STATE && std::mem::align_of::<ValueStoreRareExt>() > IS_STATE);

pub(super) struct SideCell {
    /// Null, the address of a `Box<ValueStoreRareExt>`, or that of a `StateRef` with [`IS_STATE`]; the cell owns it.
    word: Cell<*mut u8>,
    owns: PhantomData<(Box<ValueStoreRareExt>, StateRef)>,
}

impl SideCell {
    pub const fn new() -> Self {
        Self { word: Cell::new(std::ptr::null_mut()), owns: PhantomData }
    }

    #[inline(always)]
    fn is_state(&self) -> bool {
        self.word.get().addr() & IS_STATE != 0
    }

    /// The rare part, which stays where it is once it was made.
    #[inline(always)]
    pub fn get(&self) -> Option<&ValueStoreRareExt> {
        if self.is_state() {
            return None;
        }
        // SAFETY: without the mark the word is null or the box of the cell, which only its drop releases.
        unsafe { (self.word.get() as *const ValueStoreRareExt).as_ref() }
    }

    /// The rare part, made now if there is none. A state that is alone moves into it.
    #[inline]
    pub fn get_or_make(&self) -> &ValueStoreRareExt {
        match self.get() {
            Some(rare) => rare,
            None => self.make(),
        }
    }

    #[cold]
    #[inline(never)]
    fn make(&self) -> &ValueStoreRareExt {
        let rare = Box::<ValueStoreRareExt>::default();
        rare.style.set(self.take_state());
        self.word.set(Box::into_raw(rare) as *mut u8);
        self.get().expect("the rare part was made")
    }

    pub fn get_mut(&mut self) -> Option<&mut ValueStoreRareExt> {
        if self.is_state() {
            return None;
        }
        // SAFETY: as in `get`, and the cell is borrowed alone.
        unsafe { (self.word.get() as *mut ValueStoreRareExt).as_mut() }
    }

    fn take_state(&self) -> Option<StateRef> {
        if !self.is_state() {
            return None;
        }
        let word = self.word.replace(std::ptr::null_mut());
        // SAFETY: a marked word came from `StateRef::into_raw`, and the cell gives up its hold here.
        Some(unsafe { StateRef::from_raw(word.map_addr(|word| word & !IS_STATE) as *const StyleState) })
    }

    /// The state where it is.
    ///
    /// # Safety
    /// The state is not replaced while the reference is used.
    #[inline(always)]
    pub unsafe fn peek_state(&self) -> Option<&StyleState> {
        let word = self.word.get();
        if word.is_null() {
            return None;
        }
        if self.is_state() {
            // SAFETY: a marked word is a state that the cell holds.
            return Some(unsafe { &*(word.map_addr(|word| word & !IS_STATE) as *const StyleState) });
        }
        // SAFETY: as in `get`; the caller keeps the state.
        unsafe { (*(word as *const ValueStoreRareExt)).style.peek().map(|state| &**state) }
    }

    #[inline]
    pub fn state(&self) -> Option<StateRef> {
        // SAFETY: the reference ends with the hold that is made of it.
        unsafe { self.peek_state() }.map(StyleState::hold)
    }

    /// Has another state of the same set in the place of the one there is: the hold is one on the set, and stays.
    ///
    /// # Safety
    /// `to` is a state of the set of the state there is.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub unsafe fn turn_state(&self, to: std::ptr::NonNull<StyleState>) {
        if self.is_state() {
            return self.word.set(to.as_ptr().cast::<u8>().map_addr(|word| word | IS_STATE));
        }
        let Some(rare) = self.get() else { return };
        if let Some(state) = rare.style.take() {
            state.into_raw();
            // SAFETY: the hold on the set that the other state gave away.
            rare.style.set(Some(unsafe { StateRef::from_raw(to.as_ptr()) }));
        }
    }

    pub fn set_state(&self, state: Option<StateRef>) {
        if let Some(rare) = self.get() {
            return rare.style.set(state);
        }
        let word = state.map_or(std::ptr::null(), |state| state.into_raw().map_addr(|word| word | IS_STATE));
        // The old one goes when the cell has the new one.
        let old = self.take_state();
        self.word.set(word as *mut u8);
        drop(old);
    }
}

impl Drop for SideCell {
    fn drop(&mut self) {
        drop(self.take_state());
        let rare = self.word.replace(std::ptr::null_mut()) as *mut ValueStoreRareExt;
        if !rare.is_null() {
            // SAFETY: the box of the cell.
            drop(unsafe { Box::from_raw(rare) });
        }
    }
}
