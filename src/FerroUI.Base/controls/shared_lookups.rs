//! What an element answered for a key of a resource, shared by all that ask it: the elements below it that follow the same
//! resource find it once. An addition (FerroUI deviation): the reference looks through the dictionaries of each host for each
//! question, as the host of the application did before it kept its answers (`type_lookups`, `string_lookups`).
//!
//! The answers hold until a resource changes: every change of a dictionary that has an owner, every owner that comes or goes
//! and every notification of a host ([`changed`]) ends all of them.

use super::resource_key::ResourceKeyBuildHasher;
use super::{ResourceKey, ResourceValue};
use crate::data::core::{ValueType, ValueTypes};
use crate::styling::ThemeVariant;
use crate::{BoxedValue, DoNothingType, UnsetValueType};
use rustc_hash::FxHashMap;
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// The resource for a variant, whether it is the same for every variant, and what it is for properties of some types.
struct Answer {
    theme: Option<ThemeVariant>,
    found: Option<(ResourceValue, bool)>,
    converted: Vec<(TypeId, Option<BoxedValue>)>,
}

type Answers = FxHashMap<usize, HashMap<ResourceKey, Vec<Answer>, ResourceKeyBuildHasher>>;

crate::ferro_thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::new(Answers::default());
    /// Counts the changes.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
    /// Counts the resources that were made anew for a question.
    static ANEW: Cell<u64> = const { Cell::new(0) };
}

#[cfg(feature = "language-binding")]
crate::ferro_thread_local! {
    /// Counts what may give an element another answer than before: the changes, and those of its parents and of its theme variant.
    static ELEMENTS: Cell<u64> = const { Cell::new(1) };
}

/// An element may have another answer than before.
#[cfg(feature = "language-binding")]
#[inline]
pub fn element_answers_changed() {
    ELEMENTS.set(ELEMENTS.get().wrapping_add(1));
}

/// Where the number of the last change of what an element answers is, for a host language that keeps the answers beside it: one it was
/// given holds as long as the number is the same. It is there as long as the thread.
#[cfg(feature = "language-binding")]
pub fn element_answers_version() -> *const u64 {
    ELEMENTS.with(|version| version.as_ptr().cast_const())
}

/// What an element has so that its answers end with it: the next one at its address may have others.
/// Without a language binding there are no answers of single elements, and this is nothing.
pub(crate) struct AnswersOfElement;

#[cfg(feature = "language-binding")]
impl Drop for AnswersOfElement {
    fn drop(&mut self) {
        element_answers_changed();
    }
}

/// The number of the last change: what an element found holds for all that ask the same hosts as long as it is the same.
pub(crate) fn changes() -> u64 {
    CHANGES.get()
}

/// Is another one after a change, and after a resource that was made for one question.
pub(crate) fn stamp() -> (u64, u64) {
    (CHANGES.get(), ANEW.get())
}

/// The answers of more keys than this are no longer those of a few styles.
const MOST: usize = 4096;

/// A resource, or who has it, changed: what was answered before is no answer any more.
pub(crate) fn changed() {
    CHANGES.set(CHANGES.get().wrapping_add(1));
    #[cfg(feature = "language-binding")]
    element_answers_changed();
    // Dropped outside the borrow: a resource may have anything in it.
    let before = ANSWERS.with(|answers| answers.try_borrow_mut().map(|mut answers| if answers.is_empty() { None } else { Some(std::mem::take(&mut *answers)) }));
    drop(before);
}

/// An element begins to have resources or styles, which are empty so far: what was asked of another one at its address before is
/// no answer of it. Nobody else has another answer than before.
pub(crate) fn begins(host: usize) {
    #[cfg(feature = "language-binding")]
    element_answers_changed();
    ends(host);
}

/// An element with resources or styles leaves its tree or ends: what it answered is not held for it, as a resource may hold
/// the tree it was declared in. Asked again it finds the same.
pub(crate) fn ends(host: usize) {
    // Dropped outside the borrow, as above.
    let before = ANSWERS.try_with(|answers| answers.try_borrow_mut().map(|mut answers| answers.remove(&host)));
    drop(before);
}

/// The number of the last change, for a host language that keeps answers of its own: they hold as long as it is the same. `None`
/// where nothing may be kept.
#[cfg(feature = "language-binding")]
pub fn resource_answers_version() -> Option<u64> {
    (!super::resource_preview::is_active()).then(|| CHANGES.get().wrapping_add(ANEW.get()))
}

/// A resource is made for the question that is answered now, which is not the answer of the next.
pub(crate) fn is_made_anew() {
    ANEW.set(ANEW.get().wrapping_add(1));
    #[cfg(feature = "language-binding")]
    element_answers_changed();
}

/// What the host at `host` answers for `key`: what it answered before, or what `find` finds now.
pub(crate) fn find(host: usize, key: &ResourceKey, theme: Option<&ThemeVariant>, find: impl FnOnce() -> Option<(ResourceValue, bool)>) -> Option<(ResourceValue, bool)> {
    if super::resource_preview::is_active() {
        return find();
    }
    let known = ANSWERS.with(|answers| {
        let answers = answers.borrow();
        let answer = answers.get(&host)?.get(key)?.iter().find(|answer| answer.theme.as_ref() == theme)?;
        Some(answer.found.clone())
    });
    if let Some(found) = known {
        return found;
    }
    // Not borrowed while looking: a resource that is made may look for others, and change them.
    let before = stamp();
    let found = find();
    if stamp() == before {
        ANSWERS.with(|answers| {
            let mut answers = answers.borrow_mut();
            let of_host = answers.entry(host).or_default();
            if of_host.len() < MOST {
                of_host.entry(key.clone()).or_default().push(Answer { theme: theme.cloned(), found: found.clone(), converted: Vec::new() });
            }
        });
    }
    found
}

/// What the host at `host` answers for `key`, as a value of a property of the type `target`.
pub(crate) fn find_for_target(
    host: usize,
    key: &ResourceKey,
    theme: Option<&ThemeVariant>,
    target: ValueType,
    convert: fn(Option<BoxedValue>) -> Option<BoxedValue>,
    find: impl FnOnce() -> Option<(ResourceValue, bool)>,
) -> Option<(Option<BoxedValue>, bool)> {
    let with_answer = |look: &mut dyn FnMut(&mut Answer)| {
        ANSWERS.with(|answers| {
            let mut answers = answers.borrow_mut();
            let of_key = answers.get_mut(&host).and_then(|answers| answers.get_mut(key));
            if let Some(answer) = of_key.and_then(|all| all.iter_mut().find(|answer| answer.theme.as_ref() == theme)) {
                look(answer);
            }
        });
    };
    let mut known = None;
    with_answer(&mut |answer| {
        let converted = answer.converted.iter().find(|(id, _)| *id == target.id()).map(|(_, value)| value.clone());
        known = match &answer.found {
            Some((_, is_invariant)) => converted.map(|value| Some((value, *is_invariant))),
            None => Some(None),
        };
    });
    if let Some(known) = known {
        return known;
    }
    let (value, is_invariant) = self::find(host, key, theme, find)?;
    let before = stamp();
    let converted = convert_for_target(convert(value), target);
    if stamp() == before {
        with_answer(&mut |answer| answer.converted.push((target.id(), converted.clone())));
    }
    Some((converted, is_invariant))
}

/// A resource as a value of a property of the type `target`.
#[doc(hidden)]
pub fn convert_for_target(value: Option<BoxedValue>, target: ValueType) -> Option<BoxedValue> {
    if value.as_ref().is_some_and(|value| value.is::<UnsetValueType>() || value.is::<DoNothingType>()) {
        return value;
    }
    if let Some(cast) = value.as_ref().and_then(|value| ValueTypes::try_cast(value, target)) {
        return Some(cast);
    }
    if target.is::<String>() || target.is::<Option<String>>() {
        return value;
    }
    match ValueTypes::try_convert(value.as_ref(), target) {
        Some(converted) => converted,
        None => value,
    }
}
