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
use crate::data::{BindingBase, ResourceFound};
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
    static BESIDE: RefCell<Vec<Option<Beside>>> = const { RefCell::new(Vec::new()) };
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

/// What a setter of a resource gave the last element. The next ones are mostly beside it, and find the same without walking up: they have the
/// parent, the variant of the theme and no resources of their own, and no resource and no place above has changed.
#[cfg(feature = "language-binding")]
struct Beside {
    binding: std::rc::Weak<dyn BindingBase>,
    property: u32,
    /// Not its address alone: another element may get that one.
    parent: crate::WeakRef<crate::StyledElement>,
    theme: Option<ThemeVariant>,
    changes: (u64, u64),
    /// Where a look begins that knows where the resource was, by its address, and where it ended.
    before: *const (),
    found: ResourceFound,
    value: Option<BoxedValue>,
}

/// How many setters are remembered: those of the styles that a page uses at a time.
#[cfg(feature = "language-binding")]
const SETTERS: usize = 64;

#[cfg(feature = "language-binding")]
fn host_address(found: &ResourceFound) -> *const () {
    use super::WeakResourceHost;
    match &found.host {
        None => std::ptr::null(),
        Some(WeakResourceHost::Element(element)) => element.address(),
        Some(WeakResourceHost::Other(host)) => host.as_ptr().cast(),
    }
}

/// `BindingBase::resolve_resource` for the setter of a style, which asks for one element after the other.
#[cfg(feature = "language-binding")]
pub(crate) fn resolve_beside(
    binding: &std::rc::Rc<dyn BindingBase>,
    element: &crate::StyledElement,
    property: &'static crate::FerroProperty,
    found: &mut ResourceFound,
) -> Option<Option<BoxedValue>> {
    let alone = element.may_have_resources() || super::resource_preview::is_active();
    let Some(StyleHostRef::Element(parent)) = (!alone).then(|| element.styling_parent()).flatten() else {
        return (**binding).resolve_resource(element, property, found);
    };
    let place = (std::rc::Rc::as_ptr(binding).cast::<()>() as usize >> 4 ^ property.id() as usize) % SETTERS;
    let changes = || (CHANGES.get(), PLACES.get());
    let theme = element.actual_theme_variant();
    let before = host_address(found);
    let known = BESIDE.with(|all| {
        let all = all.borrow();
        let known = all.get(place)?.as_ref()?;
        let is_same = known.changes == changes() && known.property == property.id() && known.before == before
            && std::ptr::addr_eq(known.binding.as_ptr(), std::rc::Rc::as_ptr(binding)) && known.parent.points_at(&parent) && known.theme == theme;
        is_same.then(|| (known.value.clone(), known.found.clone()))
    });
    if let Some((value, at)) = known {
        *found = at;
        return Some(value);
    }
    let then = changes();
    let value = (**binding).resolve_resource(element, property, found)?;
    if changes() == then {
        let now = Beside { binding: std::rc::Rc::downgrade(binding), property: property.id(), parent: parent.downgrade(), theme, changes: then, before, found: found.clone(), value: value.clone() };
        // Dropped outside the borrow, as the answers are.
        let last = BESIDE.with(|all| {
            let mut all = all.borrow_mut();
            if all.is_empty() {
                all.resize_with(SETTERS, || None);
            }
            all[place].replace(now)
        });
        drop(last);
    }
    Some(value)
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
    drop(BESIDE.with(|all| all.try_borrow_mut().map(|mut all| std::mem::take(&mut *all))));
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
