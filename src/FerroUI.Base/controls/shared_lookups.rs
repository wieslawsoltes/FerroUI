//! What an element answered for a key of a resource, shared by all that ask it: the elements below it that follow the same
//! resource find it once. An addition (FerroUI deviation): the reference looks through the dictionaries of each host for each
//! question, as the host of the application did before it kept its answers (`type_lookups`, `string_lookups`).
//!
//! The answers hold until a resource changes: every change of a dictionary that has an owner, every owner that comes or goes
//! and every notification of a host ([`changed`]) ends all of them.

use super::resource_key::ResourceKeyBuildHasher;
use super::{ResourceKey, ResourceValue};
use crate::data::core::{ValueType, ValueTypes};
#[cfg(feature = "language-binding")]
use super::WeakResourceHost;
#[cfg(feature = "language-binding")]
use crate::styling::{IStyleHost, StyleHostRef};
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
    /// Counts the changes, and the resources that are made anew for each question.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
}

#[cfg(feature = "language-binding")]
crate::ferro_thread_local! {
    /// Counts what may give an element another answer than before: the changes, and those of its parents and of its theme variant.
    static ELEMENTS: Cell<u64> = const { Cell::new(1) };
    /// Counts the new parents of elements with others below them.
    static PLACES: Cell<u64> = const { Cell::new(0) };
    static NEAREST: RefCell<Option<Nearest>> = const { RefCell::new(None) };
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

/// Somebody with others below got another parent: what those find above them may be something else.
#[cfg(feature = "language-binding")]
#[inline]
pub(crate) fn places_changed() {
    PLACES.set(PLACES.get().wrapping_add(1));
}

/// The numbers of the last changes of resources and of places above elements: what elements at the same place find is the same while they are.
#[cfg(feature = "language-binding")]
pub(crate) fn versions() -> (u64, u64) {
    (CHANGES.get(), PLACES.get())
}

/// Where the elements below the last parent look for resources first: most that ask are beside each other.
#[cfg(feature = "language-binding")]
struct Nearest {
    parent: crate::WeakRef<crate::StyledElement>,
    versions: (u64, u64),
    place: Option<WeakResourceHost>,
}

/// Where a look for a resource begins to find some: at the element, or at the next host above it that may have resources. None where there is none.
/// Two elements with the same place find the same for the same variant of the theme.
#[cfg(feature = "language-binding")]
pub(crate) fn place_of(element: &crate::StyledElement) -> Option<WeakResourceHost> {
    if element.may_have_resources() {
        return Some(WeakResourceHost::Element(element.to_ref().downgrade()));
    }
    let parent = match element.styling_parent()? {
        StyleHostRef::Element(parent) => parent,
        host => return Some(host.to_resource_host().downgrade()),
    };
    let now = versions();
    let known = NEAREST.with(|nearest| {
        let nearest = nearest.borrow();
        nearest.as_ref().filter(|nearest| nearest.versions == now && nearest.parent.points_at(&parent)).map(|nearest| nearest.place.clone())
    });
    known.unwrap_or_else(|| {
        let mut above = Some(StyleHostRef::Element(parent.clone()));
        while let Some(StyleHostRef::Element(host)) = &above {
            if host.may_have_resources() {
                break;
            }
            above = host.styling_parent();
        }
        let place = above.map(|host| host.to_resource_host().downgrade());
        let nearest = Nearest { parent: parent.downgrade(), versions: now, place: place.clone() };
        NEAREST.with(|last| *last.borrow_mut() = Some(nearest));
        place
    })
}

/// Whether two places are one.
#[cfg(feature = "language-binding")]
pub(crate) fn is_same_place(a: &Option<WeakResourceHost>, b: &Option<WeakResourceHost>) -> bool {
    match (a, b) {
        (Some(WeakResourceHost::Element(a)), Some(WeakResourceHost::Element(b))) => a.ptr_eq(b),
        (Some(WeakResourceHost::Other(a)), Some(WeakResourceHost::Other(b))) => std::ptr::addr_eq(a.as_ptr(), b.as_ptr()),
        (None, None) => true,
        _ => false,
    }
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

fn count() {
    CHANGES.set(CHANGES.get().wrapping_add(1));
    #[cfg(feature = "language-binding")]
    element_answers_changed();
}

/// The answers of more keys than this are no longer those of a few styles.
const MOST: usize = 4096;

/// A resource, or who has it, changed: what was answered before is no answer any more.
pub(crate) fn changed() {
    count();
    // Dropped outside the borrow: a resource may have anything in it.
    let before = ANSWERS.with(|answers| answers.try_borrow_mut().map(|mut answers| if answers.is_empty() { None } else { Some(std::mem::take(&mut *answers)) }));
    drop(before);
    #[cfg(feature = "language-binding")]
    crate::styling::engine::found::forget_found();
}

/// An element begins to have resources or styles, which are empty so far: what was asked of another one at its address before is
/// no answer of it. Nobody else has another answer than before.
pub(crate) fn begins(host: usize) {
    #[cfg(feature = "language-binding")]
    element_answers_changed();
    // Dropped outside the borrow, as above.
    let before = ANSWERS.with(|answers| answers.try_borrow_mut().map(|mut answers| answers.remove(&host)));
    drop(before);
}

/// The number of the last change, for a host language that keeps answers of its own: they hold as long as it is the same. `None`
/// where nothing may be kept.
#[cfg(feature = "language-binding")]
pub fn resource_answers_version() -> Option<u64> {
    (!super::resource_preview::is_active()).then(|| CHANGES.get())
}

/// [`changed`] for a provider of another crate whose resources change without a notification.
#[cfg(feature = "language-binding")]
pub fn resource_answers_changed() {
    changed();
}

/// A resource is made for the question that is answered now, which is not the answer of the next.
pub(crate) fn is_made_anew() {
    count();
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
    let before = CHANGES.get();
    let found = find();
    if CHANGES.get() == before {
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
    let before = CHANGES.get();
    let converted = convert_for_target(convert(value), target);
    if CHANGES.get() == before {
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
