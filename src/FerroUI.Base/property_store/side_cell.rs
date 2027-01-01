//! The word of a store for what few objects have: the rare part of the store, the state that the styles of the object
//! give it, what a template gives it, or several of them. An object with a state alone needs no rare part: the word is
//! the state then, marked by its lowest bit. A part of a template with nothing more than that and its state has the
//! small [`TemplatePart`], marked by the next bit, which holds the state as well. Both move into the rare part when
//! that is made. A reader of the memory of the object (`StoreLayout`) sees a word that is not null in each of the cases.

use super::template_part::{Part, PartBox, TemplatePart};
use super::ValueStoreRareExt;
use crate::styling::engine::{StateRef, StyleState};
use std::cell::Cell;
use std::marker::PhantomData;
use std::ptr::NonNull;

pub(super) const IS_STATE: usize = 1;
pub(super) const IS_TEMPLATE: usize = 2;
pub(super) const MARKS: usize = IS_STATE | IS_TEMPLATE;
const _: () = assert!(
    std::mem::align_of::<StyleState>() > MARKS
        && std::mem::align_of::<ValueStoreRareExt>() > MARKS
        && std::mem::align_of::<TemplatePart>() > MARKS
);

pub(super) struct SideCell {
    /// Null, the address of a `Box<ValueStoreRareExt>`, that of a `StateRef` with [`IS_STATE`], or that of a
    /// [`PartBox`] with [`IS_TEMPLATE`]; the cell owns it.
    word: Cell<*mut u8>,
    owns: PhantomData<(Box<ValueStoreRareExt>, StateRef, PartBox)>,
}

impl SideCell {
    pub const fn new() -> Self {
        Self { word: Cell::new(std::ptr::null_mut()), owns: PhantomData }
    }

    #[inline(always)]
    pub(super) fn raw_word(&self) -> *mut u8 {
        self.word.get()
    }

    #[inline(always)]
    fn is_state(&self) -> bool {
        self.word.get().addr() & IS_STATE != 0
    }

    #[inline(always)]
    fn is_template(&self) -> bool {
        self.word.get().addr() & IS_TEMPLATE != 0
    }

    /// The rare part, which stays where it is once it was made.
    #[inline(always)]
    pub fn get(&self) -> Option<&ValueStoreRareExt> {
        if self.word.get().addr() & MARKS != 0 {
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
    #[optimize(size)]
    #[inline(never)]
    fn make(&self) -> &ValueStoreRareExt {
        let rare = Box::<ValueStoreRareExt>::default();
        match self.take_lone_template() {
            Some(part) => {
                rare.style.set(part.part().style.take());
                rare.template.set(Some(part));
            }
            None => rare.style.set(self.take_state()),
        }
        self.word.set(Box::into_raw(rare) as *mut u8);
        self.get().expect("the rare part was made")
    }

    pub fn get_mut(&mut self) -> Option<&mut ValueStoreRareExt> {
        if self.word.get().addr() & MARKS != 0 {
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

    /// The template part of a cell without a rare part: the word is null afterwards.
    fn take_lone_template(&self) -> Option<PartBox> {
        let part = self.lone_template()?;
        self.word.set(std::ptr::null_mut());
        // SAFETY: the word came from `into_raw` in `set_lone_template`, and the cell gave it up.
        Some(unsafe { PartBox::from_raw(part) })
    }

    /// The template part of a cell without a rare part, which the cell keeps.
    #[inline(always)]
    fn lone_template(&self) -> Option<NonNull<TemplatePart>> {
        if !self.is_template() {
            return None;
        }
        NonNull::new(self.word.get().map_addr(|word| word & !MARKS) as *mut TemplatePart)
    }

    fn set_lone_template(&self, part: PartBox) {
        debug_assert!(self.word.get().is_null());
        self.word.set((part.into_raw().as_ptr() as *mut u8).map_addr(|word| word | IS_TEMPLATE));
    }

    /// What a template gives the object.
    ///
    /// # Safety
    /// The part is not taken out or changed ([`change_template`](Self::change_template)) while the reference is used. Moving it into a rare part leaves
    /// it where it is.
    #[inline]
    pub unsafe fn template(&self) -> Option<Part<'_>> {
        if let Some(part) = self.lone_template() {
            // SAFETY: a word with this mark is a part that the cell holds.
            return Some(unsafe { Part::new(part) });
        }
        // SAFETY: the caller keeps the part.
        self.get().and_then(|rare| unsafe { rare.template.peek() }).map(PartBox::part)
    }

    /// Changes the part for what a template gives the object, which is what `make` gives if there is none. Both run no code but that of the part.
    pub fn change_template<R>(&self, make: impl FnOnce() -> PartBox, change: impl FnOnce(&mut PartBox) -> R) -> R {
        if let Some(rare) = self.get() {
            let mut part = rare.template.take().unwrap_or_else(make);
            let result = change(&mut part);
            rare.template.set(Some(part));
            return result;
        }
        let mut part = self.take_lone_template().unwrap_or_else(|| {
            let part = make();
            part.part().style.set(self.take_state());
            part
        });
        let result = change(&mut part);
        self.set_lone_template(part);
        result
    }

    /// Takes what a template gives the object out. A state it held stays with the cell.
    pub fn take_template(&self) -> Option<PartBox> {
        if let Some(rare) = self.get() {
            return rare.template.take();
        }
        let part = self.take_lone_template()?;
        let state = part.part().style.take();
        self.set_state(state);
        Some(part)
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
        if let Some(part) = self.lone_template() {
            // SAFETY: as in `template`; the caller keeps the state.
            return unsafe { (*part.as_ptr()).style.peek() }.map(|state| &**state);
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
        let style = match self.lone_template() {
            // SAFETY: nothing takes the part out while its state is replaced.
            Some(part) => Some(unsafe { &(*part.as_ptr()).style }),
            None => self.get().map(|rare| &rare.style),
        };
        if let Some((style, state)) = style.and_then(|style| Some((style, style.take()?))) {
            state.into_raw();
            // SAFETY: the hold on the set that the other state gave away.
            style.set(Some(unsafe { StateRef::from_raw(to.as_ptr()) }));
        }
    }

    pub fn set_state(&self, state: Option<StateRef>) {
        if let Some(rare) = self.get() {
            return rare.style.set(state);
        }
        if self.is_template() {
            // SAFETY: nothing takes the part out while its state is replaced: a state that goes runs no code of a store.
            return unsafe { self.template() }.expect("the part is there").style.set(state);
        }
        let word = state.map_or(std::ptr::null(), |state| state.into_raw().map_addr(|word| word | IS_STATE));
        // The old one goes when the cell has the new one.
        let old = self.take_state();
        self.word.set(word as *mut u8);
        drop(old);
    }
}

impl Drop for SideCell {
    /// Most objects have nothing here.
    #[inline]
    fn drop(&mut self) {
        if !self.word.get().is_null() {
            self.let_go();
        }
    }
}

impl SideCell {
    /// Releases what the cell has.
    #[inline(never)]
    fn let_go(&mut self) {
        #[cfg(test)]
        super::LOOKED_FOR.set(super::LOOKED_FOR.get() + 1);
        drop(self.take_lone_template());
        drop(self.take_state());
        let rare = self.word.replace(std::ptr::null_mut()) as *mut ValueStoreRareExt;
        if !rare.is_null() {
            // SAFETY: the box of the cell.
            drop(unsafe { Box::from_raw(rare) });
        }
    }
}
