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
use crate::styling::surroundings::Surroundings;
use crate::styling::ThemeVariant;
use crate::{BoxedValue, DoNothingType, UnsetValueType};
#[cfg(feature = "language-binding")]
use crate::{StyledElement, WeakRef};
use rustc_hash::FxHashMap;
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
#[cfg(feature = "language-binding")]
use std::rc::{Rc, Weak};

/// The resource for a variant, whether it is the same for every variant, and what it is for properties of some types.
struct Answer {
    theme: Option<ThemeVariant>,
    found: Option<(ResourceValue, bool)>,
    converted: Vec<(TypeId, Option<BoxedValue>)>,
}

type Answers = FxHashMap<usize, HashMap<ResourceKey, Vec<Answer>, ResourceKeyBuildHasher>>;

/// An answer to an asker that has the key a dictionary or a binding keeps, found by the address of the key: who follows a resource asks with the same key
/// each time, and its text is neither hashed nor compared for each host on the way.
struct Known {
    host: usize,
    /// The address of the text or of the type, which nobody else gets while `_key` is there.
    address: usize,
    theme: Option<ThemeVariant>,
    found: Option<(ResourceValue, bool)>,
    _key: ResourceKey,
}

impl Known {
    /// So many answers there are, each at the place that its host and its key say.
    const PLACES: usize = 64;

    #[inline]
    fn place(host: usize, address: usize) -> usize {
        (((host >> 4) as u64 ^ ((address >> 3) as u64).rotate_left(32)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize
    }

    /// The address of a key that is known by it.
    #[inline]
    fn address(key: &ResourceKey) -> Option<usize> {
        match key {
            ResourceKey::String(text) => Some(std::rc::Rc::as_ptr(text) as *const u8 as usize),
            ResourceKey::Type(type_) => Some(std::ptr::from_ref(*type_) as usize),
            ResourceKey::Object(_) => None,
        }
    }

    #[inline]
    fn find(host: usize, address: usize, theme: Option<&ThemeVariant>) -> Option<Option<(ResourceValue, bool)>> {
        KNOWN.with(|known| {
            let known = known.borrow();
            let answer = known.get(Self::place(host, address))?.as_ref()?;
            (answer.host == host && answer.address == address && ThemeVariant::both_find_the_same(answer.theme.as_ref(), theme)).then(|| answer.found.clone())
        })
    }

    fn keep(self) {
        let before = KNOWN.with(|known| {
            let mut known = known.borrow_mut();
            if known.is_empty() {
                known.resize_with(Self::PLACES, || None);
            }
            known[Self::place(self.host, self.address)].replace(self)
        });
        drop(before);
    }

    /// The answers of a host, taken out for the caller to drop.
    fn take_of(host: usize) -> Vec<Self> {
        let of_host = |known: &RefCell<Vec<Option<Self>>>| {
            let Ok(mut known) = known.try_borrow_mut() else { return Vec::new() };
            known.iter_mut().filter_map(|known| known.take_if(|known| known.host == host)).collect()
        };
        KNOWN.try_with(of_host).unwrap_or_default()
    }
}

crate::ferro_thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::new(Answers::default());
    /// Some of the answers, by the address of their key: with every change of those it is empty again.
    static KNOWN: RefCell<Vec<Option<Known>>> = const { RefCell::new(Vec::new()) };
    /// Counts the changes, and the answers that are for one question alone ([`is_made_anew`]).
    static CHANGES: Cell<u64> = const { Cell::new(0) };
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

/// The number of the last change of resources: what elements at the same place find is the same while it is.
#[inline]
pub(crate) fn version() -> u64 {
    CHANGES.get()
}

/// What is above an element where it looks for a resource: the element itself where it may have some, and the record of the hosts above it. Two elements at
/// one place find the same for the same variant of the theme while no resource changes, wherever they or their hosts were moved meanwhile: an element that
/// has other hosts above it is at another place. It keeps the addresses of both, not the element or the record.
#[cfg(feature = "language-binding")]
pub(crate) struct Place {
    /// The address, which nobody else gets while there is a reference.
    own: Option<(usize, WeakRef<StyledElement>)>,
    above: Weak<Surroundings>,
}

#[cfg(feature = "language-binding")]
impl Place {
    pub fn of(element: &StyledElement) -> Self {
        let own = element.may_have_resources().then(|| (std::ptr::from_ref(element) as usize, element.to_ref().downgrade()));
        Self { own, above: Rc::downgrade(&element.surroundings()) }
    }

    /// Whether an element is there, without the place of it.
    #[inline]
    pub fn is_of(&self, element: &StyledElement) -> bool {
        let own = self.own.as_ref().map(|(address, _)| *address);
        own == element.may_have_resources().then(|| std::ptr::from_ref(element) as usize) && element.is_in(&self.above)
    }
}

/// Where a state has its resources from: for elements at the place it is what they find.
#[cfg(feature = "language-binding")]
pub(crate) struct Looked {
    place: Place,
    theme: Option<ThemeVariant>,
    version: u64,
}

#[cfg(feature = "language-binding")]
impl Looked {
    pub fn at(element: &StyledElement, theme: Option<ThemeVariant>, version: u64) -> Self {
        Self { place: Place::of(element), theme, version }
    }

    /// Whether an element that has a theme variant would find the same.
    #[inline]
    pub fn is_for(&self, element: &StyledElement, theme: Option<&ThemeVariant>, version: u64) -> bool {
        self.version == version && ThemeVariant::both_find_the_same(self.theme.as_ref(), theme) && self.place.is_of(element)
    }

    /// Whether resources changed since.
    pub fn is_old(&self, version: u64) -> bool {
        self.version != version
    }
}

/// Notes that a cached answer for `object` was written to the shared resource answer table so dropping `object` invalidates that table.
#[cfg(feature = "language-binding")]
#[inline]
pub fn note_shared_answer(object: &crate::FerroObject) {
    if let Some(element) = object.downcast_ref::<StyledElement>() {
        element.mark_shared_answer();
    } else {
        element_answers_changed();
    }
}

/// Marker retained on `StyledElement`; invalidation on drop now happens in `Place::drop` only when a shared answer was recorded.
pub(crate) struct AnswersOfElement;

/// The host whose answers end with this: a host has it beside its resources and styles. An answer has the resource itself, which
/// would otherwise be there until another resource changes.
#[derive(Default)]
pub(crate) struct AnswersOfHost(Cell<usize>);

impl AnswersOfHost {
    /// The host at `host` may be asked from now on.
    pub fn begin(&self, host: usize) {
        self.0.set(host);
    }
}

impl Drop for AnswersOfHost {
    /// Most elements were never asked, which is seen without a call.
    #[inline]
    fn drop(&mut self) {
        if self.0.get() != 0 {
            self.end();
        }
    }
}

impl AnswersOfHost {
    #[inline(never)]
    fn end(&self) {
        let host = self.0.get();
        // Dropped outside the borrow, as in `changed`; at the end of the thread there are none any more.
        let before = ANSWERS.try_with(|answers| answers.try_borrow_mut().map(|mut answers| answers.remove(&host)));
        if matches!(before, Ok(Ok(Some(_)))) {
            drop(Known::take_of(host));
        }
        drop(before);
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
    let known = KNOWN.with(|known| known.try_borrow_mut().map(|mut known| std::mem::take(&mut *known)));
    drop((before, known));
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
    if matches!(before, Ok(Some(_))) {
        drop(Known::take_of(host));
    }
    drop(before);
}

/// The number of the last change, for a host language that keeps answers of its own: they hold as long as it is the same. `None`
/// where nothing may be kept. The application asks for it as well.
#[doc(hidden)]
pub fn resource_answers_version() -> Option<u64> {
    (!super::resource_preview::is_active()).then(|| CHANGES.get())
}

/// [`changed`] for a provider of another crate whose resources change without a notification.
#[cfg(feature = "language-binding")]
pub fn resource_answers_changed() {
    changed();
}

/// A resource is made for the question that is answered now, which is not the answer of the next. Nor is that of one that is being built or whose build failed.
pub(crate) fn is_made_anew() {
    count();
}

/// What the host at `host` answers for `key`: what it answered before, or what `find` finds now.
pub(crate) fn find(host: usize, key: &ResourceKey, theme: Option<&ThemeVariant>, find: impl FnOnce() -> Option<(ResourceValue, bool)>) -> Option<(ResourceValue, bool)> {
    if super::resource_preview::is_active() {
        return find();
    }
    let address = Known::address(key);
    if let Some(found) = address.and_then(|address| Known::find(host, address, theme)) {
        return found;
    }
    let known = ANSWERS.with(|answers| {
        let answers = answers.borrow();
        let (kept, all) = answers.get(&host)?.get_key_value(key)?;
        let answer = all.iter().find(|answer| ThemeVariant::both_find_the_same(answer.theme.as_ref(), theme))?;
        Some((answer.found.clone(), Known::address(kept) == address))
    });
    if let Some((found, is_same_key)) = known {
        // One that asks with another key each time finds nothing by its address.
        if let Some(address) = address.filter(|_| is_same_key) {
            Known { host, address, theme: theme.cloned(), found: found.clone(), _key: key.clone() }.keep();
        }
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
                // Most keys are asked for one variant.
                let of_key = of_host.entry(key.clone()).or_insert_with(|| Vec::with_capacity(1));
                of_key.push(Answer { theme: theme.cloned(), found: found.clone(), converted: Vec::new() });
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
            if let Some(answer) = of_key.and_then(|all| all.iter_mut().find(|answer| ThemeVariant::both_find_the_same(answer.theme.as_ref(), theme))) {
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
        with_answer(&mut |answer| {
            if answer.converted.is_empty() {
                // Most are asked for properties of one type.
                answer.converted.reserve_exact(1);
            }
            answer.converted.push((target.id(), converted.clone()));
        });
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

#[cfg(test)]
mod tests {
    use super::Known;
    use crate::controls::{ResourceDictionary, ResourceKey};
    use crate::styling::ThemeVariant;
    use crate::{BoxedValue, StyledElement};
    use std::rc::Rc;

    #[test]
    fn what_a_host_answered_ends_with_it() {
        let key = ResourceKey::from("Model");
        // Asked again, the answer is known by the address of the key too.
        for times in 1..4 {
            let host = StyledElement::new();
            let model: BoxedValue = Rc::new(String::from("a model"));
            let weak = Rc::downgrade(&model);
            host.resources().add(key.clone(), Some(model));
            for _ in 0..times {
                let found = host.try_get_resource_with_variance(&key, None).expect("the host has it");
                drop(found);
            }
            assert!(weak.upgrade().is_some());
            drop(host);
            assert!(weak.upgrade().is_none(), "an answer keeps the resource of a host that is gone");
        }
    }

    /// Most keys are asked for one variant, and most of what is found is for properties of one type.
    #[test]
    fn an_answer_has_room_for_itself() {
        let (host, key) = (StyledElement::new(), ResourceKey::from("Width"));
        host.resources().add(key.clone(), Some(Rc::new(2.0_f64) as BoxedValue));
        let address = std::ptr::from_ref::<StyledElement>(&host) as usize;
        // What the host itself answers is no other answer to be remembered.
        let find = || Some((Some(Rc::new(2.0_f64) as BoxedValue), true));
        let found = super::find_for_target(address, &key, None, crate::data::core::ValueType::of::<f64>(), |value| value, find);
        assert!(found.is_some_and(|(value, _)| value.is_some()));
        let room = super::ANSWERS.with(|answers| {
            let answers = answers.borrow();
            let of_key = &answers[&address][&key];
            (of_key.capacity(), of_key[0].converted.capacity())
        });
        assert_eq!(room, (1, 1));
    }

    /// Variants with one key are equal, and each finds what the variant has that it inherits from: what one found before is no answer for the other.
    #[test]
    fn what_one_variant_found_is_no_answer_for_another_one_with_its_key() {
        let host = StyledElement::new();
        let key = ResourceKey::from("Accent");
        for (variant, value) in [(ThemeVariant::light(), 1), (ThemeVariant::dark(), 2)] {
            let themed = ResourceDictionary::new();
            themed.add(key.clone(), Some(Rc::new(value) as BoxedValue));
            host.resources().theme_dictionaries().add(variant, themed.into());
        }
        let named = |parent: Option<ThemeVariant>| ThemeVariant::new("Contrast", parent);
        let below = named(Some(named(Some(ThemeVariant::dark()))));
        let all = [(named(Some(ThemeVariant::light())), Some(1)), (named(Some(ThemeVariant::dark())), Some(2)), (named(None), None), (below, Some(2))];
        assert!(all.iter().all(|(variant, _)| *variant == all[0].0));
        // Three times: found, remembered for the text, and known by the address of the key.
        for time in 0..3 {
            for (at, (variant, expected)) in all.iter().enumerate() {
                let found = host.try_get_resource_with_variance(&key, Some(variant)).and_then(|(value, _)| value);
                assert_eq!(found.and_then(|value| value.downcast_ref::<i32>().copied()), *expected, "variant {at}, time {time}");
            }
        }
    }

    /// Keys with one text are one key, whoever made them, and what the hosts have is what they answer after any change of it, however often it was asked
    /// before and with which of the keys.
    #[test]
    fn an_answer_known_by_its_key_is_the_one_a_dictionary_gives() {
        let texts = ["One", "Two", "Three"];
        let keys: Vec<ResourceKey> = texts.iter().chain(&texts).map(|text| ResourceKey::from(*text)).collect();
        let themes = [None, Some(ThemeVariant::light()), Some(ThemeVariant::dark())];
        let hosts: Vec<_> = (0..3).map(|_| StyledElement::new()).collect();
        let mut has: Vec<[Option<i32>; 3]> = vec![[None; 3]; hosts.len()];
        let mut chance = 7u64;
        let mut next = |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let mut by_address = 0;
        for step in 0..4000 {
            let (host, key) = (next(hosts.len()), next(keys.len()));
            let text = key % texts.len();
            if next(40) == 0 {
                let resources = hosts[host].resources();
                resources.remove(&keys[key]);
                has[host][text] = (next(3) != 0).then_some(step);
                if let Some(value) = has[host][text] {
                    resources.add(ResourceKey::from(texts[text]), Some(Rc::new(value) as BoxedValue));
                }
            }
            let theme = &themes[next(themes.len())];
            let address = Known::address(&keys[key]).expect("a text has one");
            by_address += usize::from(Known::find(std::ptr::from_ref(&*hosts[host]) as usize, address, theme.as_ref()).is_some());
            let found = hosts[host].try_get_resource_with_variance(&keys[key], theme.as_ref());
            let found = found.and_then(|(value, _)| value).and_then(|value| value.downcast_ref::<i32>().copied());
            assert_eq!(found, has[host][text], "step {step}");
        }
        assert!(by_address > 100, "{by_address} answers were known by the address of the key");
    }
}
