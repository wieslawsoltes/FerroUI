//! The style engine: what styles give an element is a state that all elements like it share.
//!
//! - [`names`]: classes as bits, element names as numbers.
//! - [`compile`]: a selector against an element, with the condition under which it holds as a formula over classes.
//! - `found` (with a language binding): the setters that follow a resource, as values of the states.
//! - [`set`]: the rules an element matches, the states of such a set (which rules are on, and the value of each
//!   property), and what changes between two states.
//! - This file: the sets by what elements have in common ([`Facts`]), and how they are made from the styles.
//! - `property_store::style_part`: the state of one element, and going from one state to another.
//!
//! The sets of a list of styles are made once for each kind of element. A change of a style, a selector, a collection
//! or a setter takes away what was made from its list ([`Known::touched`]). Elements keep the sets they have, as they
//! keep the frames of their styles; the styling system tells them when to look again.
//!
//! A style whose selector looks at more than that (other elements, a position, a property, a container) is matched at
//! each element, and an activator of the element turns its rule ([`Item::Open`]); the set is shared all the same.
//!
//! What a set can not express (a setter of a direct property or with a target, two setters of one property) is applied
//! with a frame of its own for each style, `StyleInstance`; the animations of a style are a part of its rule. The
//! architecture, the optimizations and their measurements are in `docs/style-engine.md`.

mod above;
pub(super) mod compile;
#[cfg(feature = "language-binding")]
pub(crate) mod found;
#[cfg(test)]
mod attached_tests;
#[cfg(test)]
mod facts_tests;
#[cfg(all(test, feature = "language-binding"))]
mod found_tests;
#[cfg(test)]
mod known_tests;
#[cfg(test)]
mod leaving_tests;
#[cfg(test)]
mod states_tests;
mod names;
mod set;
pub(super) mod table;

pub(crate) use names::{bit, class_number, epoch as names_epoch, text_mark, Mask};
use set::Key;
use set::RuleEntry;
pub(crate) use set::{is_on, set_on, AskedClasses, By, Change, Edge, EntryKind, On, Place, Rule, StateRef, StyleSet, StyleState, Winner};

use super::activators::IStyleActivator;
use super::{
    ChildSelector, ContainerQuery, ControlTheme, DescendantSelector, IStyle, Selector, SelectorMatch, SelectorMatchResult, Style, StyleBase, StyleCandidates,
    StyleHostRef, Styles,
};
use crate::controls::{ClassChange, Classes, IClassesChangedListener};
use crate::data::BindingPriority;
use crate::property_store::few::Few;
use crate::property_store::{FramePriority, FrameType};
use crate::{FerroObject, Ref, StyledElement, TypeInfo, WeakRef};
use compile::{ClassTest, Matched, Open, Split};
use ferroui_system::collections::SharedSort;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What selectors read of an element that does not change while it is styled.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Facts {
    style_key: usize,
    class: usize,
    name: u32,
    parent_name: u32,
    parent_key: usize,
}

/// What a list of styles is to an element: the theme of it, the theme of its templated parent, the styles of a host,
/// or its own styles.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Theme,
    ParentTheme,
    Host,
    Own,
}

/// The lists that give an element its rules, by their numbers, 0 for a theme that there is none of.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Lists {
    theme: u32,
    parent_theme: u32,
    /// The hosts above the element, the outermost first.
    hosts: SmallVec<[u32; 6]>,
}

impl Lists {
    fn numbers(&self) -> impl Iterator<Item = u32> + '_ {
        [self.theme, self.parent_theme].into_iter().chain(self.hosts.iter().copied()).filter(|number| *number != 0)
    }
}

/// A rule of a list for the elements with the same facts.
#[derive(Clone)]
enum Item {
    Rule(Rc<Rule>),
    /// A style whose selector looks at more than the facts: it is matched at each element.
    Open(Rc<OpenStyle>),
}

struct OpenStyle {
    style: WeakRef<StyleBase>,
    /// What has to be above an element for the selector to match it at all.
    above: Option<Above>,
    type_: FrameType,
    /// The style is in the styles of the element itself.
    is_own: bool,
    /// The selector asks for classes above the element, and nothing else that changes (`above::AboveTest`).
    above_test: Option<Rc<above::AboveTest>>,
    /// The selector asks for classes of the element or of its templated parent too.
    split: Option<Split>,
    /// [`can_share`] of the style.
    can_share: bool,
}

/// The class an element of a `>` or descendant selector has to have above it, asked before the selector is.
#[derive(Clone, Copy)]
enum Above {
    Parent(&'static TypeInfo),
    Ancestor(&'static TypeInfo),
}

impl Above {
    fn of(selector: &Selector) -> Option<Self> {
        let mut node = Some(selector);
        while let Some(selector) = node {
            if selector.is_combinator() {
                let above = selector.0.move_previous_or_parent()?.target_type()?;
                return if selector.node::<ChildSelector>().is_some() {
                    Some(Above::Parent(above))
                } else {
                    selector.node::<DescendantSelector>().map(|_| Above::Ancestor(above))
                };
            }
            node = selector.0.move_previous();
        }
        None
    }

    fn holds(self, element: &StyledElement) -> bool {
        let mut above = element.parent();
        match self {
            Above::Parent(class) => above.is_some_and(|parent| class.is_assignable_from(parent.style_key())),
            Above::Ancestor(class) => {
                while let Some(ancestor) = above {
                    if class.is_assignable_from(ancestor.style_key()) {
                        return true;
                    }
                    above = ancestor.parent();
                }
                false
            }
        }
    }
}

/// The rules of one list, or of several, for elements with the same facts.
pub(crate) struct RuleList {
    items: Box<[Item]>,
    /// The open ones, which are matched at each element.
    open: Box<[Rc<OpenStyle>]>,
    class: &'static TypeInfo,
    /// The sets by how the open styles matched: never, always, or with an activator. Those of the last kind are listed.
    sets: RefCell<Vec<(SmallVec<[u8; 8]>, RuleSet)>>,
}

type RuleSet = (Option<Rc<StyleSet>>, SmallVec<[Rc<Rule>; 2]>);

/// The rules of an element that turn by an activator of its own.
pub(crate) type Activated = (Rc<Rule>, Rc<dyn IStyleActivator>);

/// Those of one element: few have more than one.
pub(crate) type ActivatedRules = SmallVec<[Activated; 1]>;

/// What an element asks for, in a form that is compared at once: the facts, the themes and the hosts.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Asks {
    facts: Facts,
    theme: u32,
    parent_theme: u32,
    count: u32,
    hosts: [u32; 5],
}

impl Asks {
    /// `None` for an element below more hosts than have a place.
    #[inline]
    fn new(facts: Facts, theme: u32, parent_theme: u32, above: &[StyleHostRef]) -> Option<Self> {
        let mut hosts = [0; 5];
        if above.len() > hosts.len() {
            return None;
        }
        for (number, host) in hosts.iter_mut().zip(above) {
            *number = host.styles().known().number();
        }
        Some(Self { facts, theme, parent_theme, count: above.len() as u32, hosts })
    }

    /// Whether the list is one of those that are asked.
    fn has(&self, list: u32) -> bool {
        self.theme == list || self.parent_theme == list || self.hosts[..self.count as usize].contains(&list)
    }

    /// [`new`](Self::new) with the numbers of the lists of the hosts.
    #[inline]
    fn of_lists(facts: Facts, theme: u32, parent_theme: u32, lists: &[u32]) -> Option<Self> {
        let mut hosts = [0; 5];
        hosts.get_mut(..lists.len())?.copy_from_slice(lists);
        Some(Self { facts, theme, parent_theme, count: lists.len() as u32, hosts })
    }
}

impl Question for Asks {
    #[inline]
    fn place(&self) -> usize {
        let near = self.hosts[(self.count as usize).saturating_sub(1)] ^ self.theme.rotate_left(7) ^ self.parent_theme.rotate_left(13);
        let key = (self.facts.style_key as u64 >> 4) ^ u64::from(near ^ self.facts.name.rotate_left(19)) << 24;
        (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize
    }
}

/// What a [`Table`] is asked.
trait Question: Copy + PartialEq {
    /// The place where the answer is looked for first, below [`PLACES`].
    fn place(&self) -> usize;
}

/// So many places a table has: a bit for each is in the [lists](Last::lists).
const PLACES: usize = 64;
/// So many of them are compared for a question.
const NEAR: usize = 4;

/// The last answers, each at one of the few places from that of its question on. The place of a question follows from the address of a type, which is another
/// one with every link and every start, so any two kinds of elements may have the same one: with one place for each question they would take it from each
/// other for as long as elements of both come in turn.
struct Table<Q, A> {
    /// [`PLACES`] as soon as there is one.
    all: Vec<Option<(Q, A)>>,
    /// Which of its places the next question takes that finds all of them taken.
    next: usize,
}

impl<Q, A> Default for Table<Q, A> {
    fn default() -> Self {
        Self { all: Vec::new(), next: 0 }
    }
}

impl<Q: Question, A> Table<Q, A> {
    #[inline]
    fn get(&self, question: &Q) -> Option<&A> {
        if self.all.is_empty() {
            return None;
        }
        let first = question.place();
        (0..NEAR).find_map(|next| match &self.all[(first + next) % PLACES] {
            Some((known, answer)) if known == question => Some(answer),
            _ => None,
        })
    }

    /// Keeps an answer: its place, and what was there, for the caller to let go of once nothing is borrowed.
    fn put(&mut self, question: Q, answer: A) -> (usize, Option<(Q, A)>) {
        if self.all.is_empty() {
            self.all.resize_with(PLACES, || None);
        }
        let first = question.place();
        let mut near = (0..NEAR).map(|next| (first + next) % PLACES);
        let is_its_own = |place: &usize| self.all[*place].as_ref().is_some_and(|(known, _)| *known == question);
        let place = near.clone().find(is_its_own).or_else(|| near.find(|place| self.all[*place].is_none())).unwrap_or_else(|| {
            self.next = self.next.wrapping_add(1);
            (first + self.next % NEAR) % PLACES
        });
        (place, self.all[place].replace((question, answer)))
    }
}

/// The lists that were asked for last, which most elements ask for: found with one comparison, or a few. It holds what the engine
/// holds, and is emptied with every change of a list.
#[derive(Default)]
struct Last {
    generation: (u32, u32),
    /// The lists that something here is made from, in their order, each with the places it is at: a bit for each of `places` and of `likes`.
    lists: Vec<(u32, [u64; 2])>,
    places: Table<Asks, Rc<RuleList>>,
    /// The same by the scope above an element ([`Like`]), with all lists of the scope: one that has nothing for elements like it may have something
    /// after a change.
    #[cfg(not(feature = "language-binding"))]
    likes: Table<Like, (SmallVec<[u32; 6]>, Rc<RuleList>)>,
}

impl Last {
    /// Drops what is of another generation, for the caller to let go of once nothing is borrowed.
    fn renew(&mut self) -> Option<Self> {
        let now = generation();
        (self.generation != now).then(|| std::mem::replace(self, Self { generation: now, ..Self::default() }))
    }

    /// Notes that what is made from these lists comes to a place of one of the two tables.
    fn note(&mut self, lists: impl Iterator<Item = u32>, table: usize, place: usize) {
        for list in lists {
            let at = self.lists.binary_search_by_key(&list, |known| known.0).unwrap_or_else(|at| {
                self.lists.insert(at, (list, [0; 2]));
                at
            });
            self.lists[at].1[table] |= 1 << place;
        }
    }
}

/// What the rules of an element without styles of its own follow from: the facts, the themes and the scope of the styles above it. A theme or a scope
/// that is applied already is 0, as is a theme that there is none of.
#[cfg(not(feature = "language-binding"))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Like {
    facts: Facts,
    theme: u32,
    parent_theme: u32,
    scope: u32,
}

/// The places of the bits.
fn ones(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let at = bits.trailing_zeros() as usize;
        bits &= bits.wrapping_sub(1);
        (at < 64).then_some(at)
    })
}

#[cfg(not(feature = "language-binding"))]
impl Like {
    fn has(&self, theme: u32) -> bool {
        self.theme == theme || self.parent_theme == theme
    }
}

#[cfg(not(feature = "language-binding"))]
impl Question for Like {
    #[inline]
    fn place(&self) -> usize {
        let near = self.scope ^ self.theme.rotate_left(7) ^ self.parent_theme.rotate_left(13);
        let key = (self.facts.style_key as u64 >> 4) ^ u64::from(near ^ self.facts.name.rotate_left(19)) << 24;
        (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize
    }
}

/// The hosts with styles at an element and above it, by the numbers of their lists, the outermost first: a scope. An
/// element keeps the number of its scope, which its children read; a scope is given once for each chain of lists, and the
/// numbers given before a host began or stopped to have styles are not valid any more ([`hosts_changed`]). For a language binding the
/// records of what is above an element have the lists, with more (`styling::surroundings`).
#[cfg(not(feature = "language-binding"))]
struct Scopes {
    /// The next number to give; the first that is valid is in [`Counts`].
    next: u32,
    all: Vec<SmallVec<[u32; 6]>>,
    by_lists: FxHashMap<SmallVec<[u32; 6]>, u32>,
    /// Numbered style lists dropped since the scopes were cleared last.
    dead: u32,
}

#[cfg(not(feature = "language-binding"))]
impl Default for Scopes {
    fn default() -> Self {
        Self { next: 1, all: Vec::new(), by_lists: FxHashMap::default(), dead: 0 }
    }
}

/// The number of the list of a host.
pub(crate) fn list_number(styles: &Styles) -> u32 {
    styles.known().number()
}

/// The bits of classes that a selector asks for, the names given numbers where they have none; none where a name has
/// no bit or is named twice.
pub(crate) fn mask_of(names: &[String]) -> Mask {
    let mut mask = 0;
    for (index, name) in names.iter().enumerate() {
        let bit = bit(names::name_class(name));
        if bit == 0 || names[..index].contains(name) {
            return 0;
        }
        mask |= bit;
    }
    mask
}

/// A host began or stopped to have styles: the scopes are made anew.
#[cfg(feature = "language-binding")]
pub(crate) use super::surroundings::hosts_changed;

#[cfg(not(feature = "language-binding"))]
pub(crate) fn hosts_changed() {
    let _ = SCOPES.try_with(|scopes| {
        if let Ok(mut scopes) = scopes.try_borrow_mut() {
            COUNTS.with(|counts| {
                counts.first_scope.set(scopes.next);
                if counts.first_kept.get() != u32::MAX {
                    counts.first_kept.set(scopes.next);
                }
                counts.empty_scope.set(0);
                counts.other_above();
            });
            scopes.all.clear();
            if scopes.all.capacity() > 128 {
                scopes.all.shrink_to(64);
            }
            scopes.by_lists.clear();
            if scopes.by_lists.capacity() > 128 {
                scopes.by_lists.shrink_to(64);
            }
            scopes.dead = 0;
        }
    });
}

/// A style host whose list had a number was dropped: once enough are gone, clear the scope tables
/// so dead host lists do not accumulate across window/form lifecycles.
#[cfg(not(feature = "language-binding"))]
fn host_dropped() {
    let reset = SCOPES
        .try_with(|scopes| {
            let Ok(mut scopes) = scopes.try_borrow_mut() else { return false };
            if scopes.all.is_empty() {
                return false;
            }
            scopes.dead = scopes.dead.saturating_add(1);
            scopes.dead >= 32
        })
        .unwrap_or(false);
    if reset {
        hosts_changed();
    }
}

/// Whether a number that an element kept is that of a scope.
#[cfg(not(feature = "language-binding"))]
#[inline]
pub(crate) fn is_scope(number: u32) -> bool {
    number != 0 && COUNTS.with(|counts| number >= counts.first_kept.get())
}

/// Whether elements keep the scope of a place they are leaving ([`scopes_are_left`]).
#[cfg(not(feature = "language-binding"))]
#[inline]
pub(crate) fn are_scopes_left() -> bool {
    COUNTS.with(|counts| counts.first_kept.get() == u32::MAX)
}

/// Elements keep the scope of a place they are leaving: until this is said to be over, no number that an element kept is that of a scope.
#[cfg(not(feature = "language-binding"))]
pub(crate) fn scopes_are_left(are_left: bool) {
    COUNTS.with(|counts| counts.first_kept.set(if are_left { u32::MAX } else { counts.first_scope.get() }));
}

/// Whether there are no styles in a scope.
#[cfg(not(feature = "language-binding"))]
#[inline]
pub(crate) fn is_empty_scope(scope: u32) -> bool {
    COUNTS.with(|counts| counts.empty_scope.get() == scope)
}

/// An element that was in a tree has something else above it, or nothing: what a subtree that is attached meanwhile knows of the resources above it
/// ([`Stamp`]) is asked anew.
#[cfg(not(feature = "language-binding"))]
pub(crate) fn moved() {
    let _ = COUNTS.try_with(Counts::other_above);
}

/// The scope of these lists; `None` when no more numbers can be given.
#[cfg(not(feature = "language-binding"))]
pub(crate) fn scope_of(lists: &[u32]) -> Option<u32> {
    SCOPES.with(|scopes| {
        let mut scopes = scopes.borrow_mut();
        if let Some(known) = scopes.by_lists.get(lists) {
            return Some(*known);
        }
        let number = scopes.next;
        scopes.next = number.checked_add(1).filter(|next| *next < u32::MAX)?;
        if lists.is_empty() {
            COUNTS.with(|counts| counts.empty_scope.set(number));
        }
        let lists: SmallVec<[u32; 6]> = lists.into();
        scopes.all.push(lists.clone());
        scopes.by_lists.insert(lists, number);
        Some(number)
    })
}

/// The scope below `above` where an element has styles of its own, with the list `own`.
#[cfg(not(feature = "language-binding"))]
pub(crate) fn scope_with(above: u32, own: u32) -> Option<u32> {
    let mut lists = scope_lists(above);
    lists.push(own);
    scope_of(&lists)
}

#[cfg(not(feature = "language-binding"))]
pub(crate) fn scope_lists(scope: u32) -> SmallVec<[u32; 6]> {
    SCOPES.with(|scopes| {
        let scopes = scopes.borrow();
        scopes.all[(scope - COUNTS.with(|counts| counts.first_scope.get())) as usize].clone()
    })
}

/// When something above an element was looked at: as long as it is the same, no host has begun or stopped to have styles, no style that anybody was asked
/// about is another, nobody in a tree has another parent, and no resource has changed, so what was found there is there.
#[cfg(not(feature = "language-binding"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    above: u32,
    generation: (u32, u32),
    resources: u64,
}

#[cfg(not(feature = "language-binding"))]
impl Stamp {
    #[inline]
    pub fn now() -> Self {
        Self { above: COUNTS.with(|counts| counts.above.get()), generation: generation(), resources: crate::controls::shared_lookups::version() }
    }
}

/// The kinds of elements of a subtree that is attached which had neither a theme nor a rule, each with where it was: the next one like it there has none
/// either. Most elements of a large subtree are of a few such kinds, one between the others. It is for one [`Stamp`].
#[cfg(not(feature = "language-binding"))]
#[derive(Default)]
pub(crate) struct Plain {
    /// [`MOST`](Self::MOST) places as soon as there is one.
    kinds: Vec<Kind>,
    next: usize,
}

/// The facts of an element without a templated parent, with where it is; one of zeros is none.
#[cfg(not(feature = "language-binding"))]
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Kind {
    style_key: usize,
    class: usize,
    name: u32,
    scope: u32,
    themes: u32,
}

#[cfg(not(feature = "language-binding"))]
impl Kind {
    #[inline]
    fn of(element: &StyledElement, scope: u32, themes: u32) -> Self {
        let address = |kind: &'static TypeInfo| std::ptr::from_ref(kind) as usize;
        Self { style_key: address(element.style_key()), class: address(element.get_type()), name: element_name(element), scope, themes }
    }

    /// The places it may be kept at.
    #[inline]
    fn places(&self) -> impl Iterator<Item = usize> {
        let first = ((self.style_key ^ self.name as usize) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
        (0..Plain::NEAR).map(move |next| (first as usize + next) % Plain::MOST)
    }
}

#[cfg(not(feature = "language-binding"))]
impl Plain {
    /// So many kinds are kept: more are those of a tree in which no two elements are alike.
    const MOST: usize = 16;
    /// So many kinds are compared for an element.
    const NEAR: usize = 4;

    /// Whether an element without a templated parent, a theme, styles and resources of its own is of a kind that has nothing at this place: `scope` and
    /// `themes` are the numbers of what is above it.
    #[inline]
    pub fn has(&self, element: &StyledElement, scope: u32, themes: u32) -> bool {
        if self.kinds.is_empty() {
            return false;
        }
        let kind = Kind::of(element, scope, themes);
        kind.places().any(|place| self.kinds[place] == kind)
    }

    /// The list of an element that [`has`](Self::has) may be asked for was empty ([`Given::NothingForItsKind`]), and its kind has no theme. `above`: the hosts
    /// with styles above it, also those that were not asked, as none of their styles can be for the element: they tell their changes from now on.
    pub fn add(&mut self, element: &StyledElement, scope: u32, themes: u32, above: &[StyleHostRef]) {
        above.iter().for_each(|host| watch(&host.styles()));
        self.kinds.resize(Self::MOST, Kind::default());
        let kind = Kind::of(element, scope, themes);
        if kind.places().any(|place| self.kinds[place] == kind) {
            return;
        }
        // One of another place is not asked for as long as the walk is here.
        let is_free = |known: &Kind| (known.scope, known.themes) != (scope, themes);
        let place = kind.places().find(|place| is_free(&self.kinds[*place])).or_else(|| {
            self.next += 1;
            kind.places().nth(self.next % Self::NEAR)
        });
        if let Some(place) = place {
            self.kinds[place] = kind;
        }
    }
}

/// What an element without styles of its own is given by the rules for those like it.
pub(crate) enum Given {
    /// There is no rule for elements like it.
    NothingForItsKind,
    /// The rules there are for elements like it are not for this one.
    Nothing,
    Rules(Rc<StyleSet>, ActivatedRules),
}

/// The rules for an element, where one like it asked for them before. `lists`: the lists above it that have styles for its kind.
#[cfg(feature = "language-binding")]
pub(crate) fn known(element: &StyledElement, theme: Option<&Ref<ControlTheme>>, parent_theme: Option<&Ref<ControlTheme>>, lists: &[u32]) -> Option<Rc<RuleList>> {
    last_found(&Asks::of_lists(facts(element), theme_number(theme), theme_number(parent_theme), lists)?)
}

/// The rules for an element, where one like it asked for them before. `scope`: that of the styles above it, 0 where they are applied; `hosts` tells
/// which hosts these are.
#[cfg(not(feature = "language-binding"))]
pub(crate) fn known(
    element: &StyledElement,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    scope: u32,
    hosts: impl FnOnce() -> SmallVec<[StyleHostRef; 4]>,
) -> Option<Rc<RuleList>> {
    let like = Like { facts: facts(element), theme: theme_number(theme), parent_theme: theme_number(parent_theme), scope };
    let known = LAST.with(|last| {
        let last = last.borrow();
        let (_, list) = last.likes.get(&like)?;
        (last.generation == generation()).then(|| list.clone())
    });
    known.or_else(|| known_by_lists(element, like, hosts()))
}

/// [`known`] by the lists of `hosts`, which one of another scope may have asked for.
#[cfg(not(feature = "language-binding"))]
#[inline(never)]
fn known_by_lists(element: &StyledElement, like: Like, hosts: SmallVec<[StyleHostRef; 4]>) -> Option<Rc<RuleList>> {
    let key = element.style_key();
    let speaking = hosts.iter().map(|host| host.styles()).filter(|styles| styles.speaks_to(key));
    let lists: SmallVec<[u32; 6]> = speaking.map(|styles| list_number(&styles)).collect();
    let list = last_found(&Asks::of_lists(like.facts, like.theme, like.parent_theme, &lists)?)?;
    // Those that were not asked, as none of their styles can be for the element, tell their changes from now on.
    hosts.iter().for_each(|host| watch(&host.styles()));
    let all: SmallVec<[u32; 6]> = hosts.iter().map(|host| list_number(&host.styles())).collect();
    let gone = LAST.with(|last| {
        let mut last = last.borrow_mut();
        let old = last.renew();
        let (place, gone) = last.likes.put(like, (all.clone(), list.clone()));
        last.note(all.into_iter().chain([like.theme, like.parent_theme]), 1, place);
        (gone, old)
    });
    drop(gone);
    Some(list)
}

#[inline]
fn theme_number(theme: Option<&Ref<ControlTheme>>) -> u32 {
    theme.map_or(0, |theme| theme.known().number())
}

/// The rules, or an error when they are applied one by one.
type Found = Result<Rc<RuleList>, OneByOne>;

/// The styles of a list can not be shared; each is applied with a frame of its own.
#[derive(Clone, Copy)]
pub(crate) struct OneByOne;

type Foreign = (Rc<dyn IStyle>, Rc<Vec<Rc<dyn IStyle>>>);

/// What there is of one list of styles, all of which goes with a change of it.
#[derive(Default)]
struct OfList {
    /// The [ways](way) in which there are sets of the list itself: nobody looks for the others.
    ways: u16,
    /// Its sets for each kind of element, by the facts that making them read, and which those are: a list that read a name that is not there is not the
    /// list that read no name.
    parts: FxHashMap<(Facts, u8, Role), Found>,
    /// The joined sets it is in ([`Engine::joined`]).
    joined: Vec<Rc<(Facts, Lists)>>,
    /// The themes that are based on it.
    based_on: SmallVec<[u32; 2]>,
    /// Sets that know others, which they were joined with or are a part of, where one of their rules comes from the list.
    linked: Few<Weak<StyleSet>, 4>,
}

/// The rules of a set that is looked for: most are there, and nothing is made of the list then.
type Rules = SmallVec<[Rc<Rule>; 16]>;

/// The sets, by where their rules come from.
///
/// A list of styles has sets of its own, one for each kind of element it was asked for, and the sets of an element's
/// lists are joined ([`union`]). So a change of a list, or the end of one, takes away what was made from that list and
/// nothing else: a list of a single control costs the others nothing.
#[derive(Default)]
struct Engine {
    generation: (u32, u32),
    /// What there is of each list, by its number. That of 0 has what is linked by a style that is in no list or in several.
    lists: FxHashMap<u32, OfList>,
    /// The joined sets of the lists above an element.
    joined: FxHashMap<Rc<(Facts, Lists)>, Found>,
    /// The sets by their rules: equal rules are one set.
    by_rules: FxHashMap<usize, SmallVec<[Weak<StyleSet>; 1]>>,
    /// The rules of a style beside the one it knows itself, by the address of the style.
    rules: FxHashMap<usize, SmallVec<[Weak<Rule>; 1]>>,
    /// Styles that say nothing of their changes, with the children a set was made from.
    foreign: Vec<Foreign>,
}

/// What is compared for each element that is attached, together: it is one access of the thread.
struct Counts {
    /// Moves with every change of a list that sets were made from.
    changes: Cell<u32>,
    /// The first number of a scope that is valid ([`Scopes`]).
    #[cfg(not(feature = "language-binding"))]
    first_scope: Cell<u32>,
    /// The first number that an element may have kept, which is the same one; none while a subtree leaves ([`scopes_are_left`]).
    #[cfg(not(feature = "language-binding"))]
    first_kept: Cell<u32>,
    /// The scope without a list, 0 as long as nobody asked for it.
    #[cfg(not(feature = "language-binding"))]
    empty_scope: Cell<u32>,
    /// Moves with every change above an element that is told here ([`Stamp`]), those of the lists too.
    #[cfg(not(feature = "language-binding"))]
    above: Cell<u32>,
}

impl Counts {
    const fn new() -> Self {
        Self {
            changes: Cell::new(0),
            #[cfg(not(feature = "language-binding"))]
            first_scope: Cell::new(1),
            #[cfg(not(feature = "language-binding"))]
            first_kept: Cell::new(1),
            #[cfg(not(feature = "language-binding"))]
            empty_scope: Cell::new(0),
            #[cfg(not(feature = "language-binding"))]
            above: Cell::new(0),
        }
    }

    #[cfg(not(feature = "language-binding"))]
    fn other_above(&self) {
        self.above.set(self.above.get().wrapping_add(1));
    }
}

#[inline]
fn changes() -> (u32, u32) {
    (COUNTS.with(|counts| counts.changes.get()), super::setter::setters_version())
}

crate::ferro_thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
    static LAST: RefCell<Last> = RefCell::new(Last::default());
    /// How often the lists of an element were looked up.
    #[cfg(test)]
    static LOOKS: Cell<u32> = const { Cell::new(0) };
    #[cfg(not(feature = "language-binding"))]
    static SCOPES: RefCell<Scopes> = RefCell::new(Scopes::default());
    /// Some style says nothing of its changes: the engine looks at it each time.
    static HAS_FOREIGN: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Counts = const { Counts::new() };
    static NUMBER: Cell<u32> = const { Cell::new(0) };
}

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// No element gets the rules of another one in one step, goes where another one went, or loses its rules in one step.
    pub(crate) static ONE_BY_ONE: Cell<bool> = const { Cell::new(false) };
    /// How often something that was made of a list was looked for as the list changed.
    static LOOKED_FOR: Cell<u32> = const { Cell::new(0) };
    /// How often a table was asked to give out what it has of a list.
    static LISTS_TAKEN: Cell<u32> = const { Cell::new(0) };
    /// How often a part of a template was told of a class of its control.
    static PARTS_TOLD: Cell<u32> = const { Cell::new(0) };
    /// How often the facts of an element were worked out.
    static FACTS_ASKED: Cell<u32> = const { Cell::new(0) };
    /// How often the state of an element was looked for by its classes.
    static STATES_ASKED: Cell<u32> = const { Cell::new(0) };
}

/// Whether states are shared. Off, every style of an element has a frame: the engine of the original, which the tests
/// and the benchmarks compare with. An application has only the shared states; a list of styles that they cannot
/// express (`OneByOne`) is applied with frames.
#[cfg(any(test, feature = "testing"))]
#[inline]
pub(crate) fn is_enabled() -> bool {
    ENABLED.with(Cell::get)
}

#[cfg(not(any(test, feature = "testing")))]
#[inline(always)]
pub(crate) const fn is_enabled() -> bool {
    true
}

#[cfg(any(test, feature = "testing"))]
pub(crate) fn enable(value: bool) {
    ENABLED.with(|enabled| enabled.set(value));
}

/// A style that is in more than one list.
const SEVERAL: u32 = u32::MAX;

/// What the engine knows of a style or a list of styles.
#[derive(Default)]
pub(crate) struct Known {
    /// The number of a list: a collection of a host, or a theme.
    number: Cell<u32>,
    /// The list it is in, 0 when no set was made from it, or [`SEVERAL`]. A list is in itself from when something is made of it until it changes: before
    /// that, nothing has to be looked for.
    list: Cell<u32>,
}

impl Known {
    /// Something of it changed: what was made from its list is not given out again.
    #[inline]
    pub(super) fn touched(&self) {
        let (number, list) = (self.number.get(), self.list.get());
        if number | list != 0 {
            let is_itself = number == list;
            if is_itself {
                self.list.set(0);
            }
            if !touched(number, list) && is_itself {
                self.list.set(number);
            }
        }
    }

    /// It leaves the list it is in. Whether it was in one.
    fn leave(&self) -> bool {
        let (number, list) = (self.number.get(), self.list.replace(0));
        // A list that something was made of itself as well.
        if number != 0 && list != 0 {
            touched(number, number);
        }
        list != 0
    }

    #[inline]
    pub(super) fn list(&self) -> u32 {
        self.list.get()
    }

    /// Whether anybody has its number, or that of the list it is in.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(super) fn is_known(&self) -> bool {
        self.number.get() | self.list.get() != 0
    }

    pub(super) fn join(&self, list: u32) {
        let known = self.list.get();
        self.list.set(if known == 0 || known == list { list } else { SEVERAL });
    }

    fn number(&self) -> u32 {
        if self.number.get() == 0 {
            self.number.set(NUMBER.with(|number| {
                number.set(number.get() + 1);
                number.get()
            }));
        }
        self.number.get()
    }
}

impl Drop for Known {
    fn drop(&mut self) {
        // The sets hold the setters of the list. A style in it goes with the list, or was taken out of it.
        self.leave();
        #[cfg(not(feature = "language-binding"))]
        if self.number.get() != 0 {
            host_dropped();
        }
    }
}

/// What a change of a list lets go of. It goes once nothing is borrowed: what ends with it may ask for rules.
#[derive(Default)]
struct Gone {
    lists: SmallVec<[OfList; 1]>,
    joined: SmallVec<[Found; 4]>,
}

/// Lets go of what is made of a list, `list`, and of the list with the number `number`, 0 for none. Whether it could be looked for.
#[cold]
#[optimize(size)]
fn touched(number: u32, list: u32) -> bool {
    let _ = COUNTS.try_with(|counts| {
        counts.changes.set(counts.changes.get().wrapping_add(1));
        #[cfg(not(feature = "language-binding"))]
        counts.other_above();
    });
    if list == 0 {
        // Nothing was made of the list since it changed.
        return true;
    }
    #[cfg(test)]
    LOOKED_FOR.set(LOOKED_FOR.get() + 1);
    let told = ENGINE.try_with(|engine| {
        let (mut gone, mut whole) = (Gone::default(), None);
        // The lists whose sets are gone; every one while the engine can not say which.
        let mut lists: Option<SmallVec<[u32; 4]>> = None;
        let known = engine.try_borrow_mut().map(|mut engine| {
            if list == SEVERAL {
                whole = Some(std::mem::take(&mut *engine));
                return;
            }
            let mut known: SmallVec<[u32; 4]> = [number, list].into_iter().filter(|number| *number != 0).collect();
            known.dedup();
            let mut at = 0;
            // Those of a style that is in no list, or in several, go with any.
            gone.lists.extend(engine.take(0));
            while let Some(number) = known.get(at).copied() {
                at += 1;
                let Some(of) = engine.take(number) else { continue };
                gone.joined.extend(of.joined.iter().filter_map(|key| engine.joined.remove(key)));
                for theme in &of.based_on {
                    if !known.contains(theme) {
                        known.push(*theme);
                    }
                }
                gone.lists.push(of);
            }
            lists = Some(known);
        });
        match &lists {
            Some(lists) => forget_last_of(lists),
            None => forget_last(),
        }
        forget(gone.lists.iter());
        whole.iter().for_each(Engine::cut);
        known.is_ok()
    });
    told.unwrap_or_else(|_| {
        forget_last();
        false
    })
}

fn forget_last() {
    let last = LAST.try_with(|last| last.try_borrow_mut().map(|mut last| std::mem::take(&mut *last)));
    drop(last);
}

/// As [`forget_last`], for what one of these lists is in.
fn forget_last_of(lists: &[u32]) {
    let gone = LAST.try_with(|last| {
        last.try_borrow_mut().map(|mut last| {
            let last = &mut *last;
            let mut gone: SmallVec<[Rc<RuleList>; 4]> = SmallVec::new();
            for list in lists {
                let Ok(at) = last.lists.binary_search_by_key(list, |known| known.0) else { continue };
                let (_, of) = last.lists.remove(at);
                // What another one asked for may have come to the place since.
                gone.extend(ones(of[0]).filter_map(|at| last.places.all[at].take_if(|(asks, _)| asks.has(*list))).map(|(_, found)| found));
                #[cfg(not(feature = "language-binding"))]
                gone.extend(ones(of[1]).filter_map(|at| last.likes.all[at].take_if(|(like, (all, _))| like.has(*list) || all.contains(list))).map(|(_, (_, found))| found));
            }
            gone
        })
    });
    drop(gone);
}

/// The lists for what an element asks, when they were asked for since the last change.
#[inline]
fn last_found(asks: &Asks) -> Option<Rc<RuleList>> {
    #[cfg(test)]
    LOOKS.set(LOOKS.get() + 1);
    LAST.with(|last| {
        let last = last.borrow();
        let list = last.places.get(asks)?;
        (last.generation == generation() && !HAS_FOREIGN.with(Cell::get)).then(|| list.clone())
    })
}

fn keep_last(asks: Asks, list: &Rc<RuleList>) {
    let gone = LAST.with(|last| {
        let mut last = last.borrow_mut();
        let old = last.renew();
        let (place, gone) = last.places.put(asks, list.clone());
        last.note(asks.hosts[..asks.count as usize].iter().copied().chain([asks.theme, asks.parent_theme]), 0, place);
        (gone, old)
    });
    drop(gone);
}

fn generation() -> (u32, u32) {
    (super::setter::setters_version(), crate::property_store::metadata_generation())
}

/// Cuts the links between the sets of these lists.
fn forget<'a>(lists: impl Iterator<Item = &'a OfList>) {
    lists.flat_map(|of| of.linked.iter()).filter_map(Weak::upgrade).for_each(|set| set.forget());
}

impl Engine {
    /// Cuts the links between sets.
    fn cut(&self) {
        forget(self.lists.values());
    }

    /// Notes a set that knows others, all rules of which are in `all`: it lets go of them with the first change of a list that one of these is in.
    fn link(&mut self, set: &Rc<StyleSet>, all: &StyleSet) {
        let mut lists: SmallVec<[u32; 6]> = SmallVec::new();
        for rule in all.rules.iter() {
            let list = rule.style.upgrade().map_or(0, |style| style.known().list());
            let list = if list == SEVERAL { 0 } else { list };
            if !lists.contains(&list) {
                lists.push(list);
            }
        }
        for list in lists {
            let set = Rc::downgrade(set);
            match &mut self.of_list(list).linked {
                Few::List(sets) if !sets.is_empty() => push_alive(sets, set, |sets| {
                    sets.retain(|set| set.strong_count() > 0);
                    sets.sort_unstable_by_key(Weak::as_ptr);
                    sets.dedup_by(|a, b| a.ptr_eq(b));
                }),
                // The list of one panel links a set or two.
                sets => sets.push(set),
            }
        }
    }

    fn of_list(&mut self, list: u32) -> &mut OfList {
        self.lists.entry(list).or_default()
    }

    /// Takes out what there is of a list.
    fn take(&mut self, list: u32) -> Option<OfList> {
        #[cfg(test)]
        LISTS_TAKEN.set(LISTS_TAKEN.get() + 1);
        self.lists.remove(&list)
    }

    /// The set with these rules; `None` without a rule.
    fn set_of(&mut self, mut rules: Rules, class: &'static TypeInfo) -> Option<Rc<StyleSet>> {
        if rules.is_empty() {
            return None;
        }
        rules.sort_shared_by_key(|rule| std::cmp::Reverse(rule.rank));
        let hash = rules.iter().fold(class as *const TypeInfo as usize, |hash, rule| {
            hash.rotate_left(5) ^ Rc::as_ptr(rule) as usize
        });
        let known = self.by_rules.entry(hash).or_default();
        known.retain(|set| set.strong_count() > 0);
        if let Some(set) = known.iter().filter_map(Weak::upgrade).find(|set| std::ptr::eq(set.class, class) && set.same_rules(&rules)) {
            return Some(set);
        }
        let set = StyleSet::new(rules.into_vec(), class, 0);
        known.push(Rc::downgrade(&set));
        // What is gone leaves an empty entry: they are looked for when there are as many as sets.
        if self.by_rules.len() > 1024 && self.by_rules.len().is_power_of_two() {
            self.by_rules.retain(|_, sets| sets.iter().any(|set| set.strong_count() > 0));
            self.rules.retain(|_, rules| rules.iter().any(|rule| rule.strong_count() > 0));
        }
        Some(set)
    }
}

/// Adds one to a list whose other ones may be of no use any more without having left it: `clear` takes these out, each time there are twice as many.
fn push_alive<T>(all: &mut Vec<T>, one: T, clear: impl FnOnce(&mut Vec<T>)) {
    if all.len() >= 64 && all.len().is_power_of_two() {
        clear(all);
    }
    all.push(one);
}

/// Runs `work` with the sets that hold now.
fn with_engine<R>(work: impl FnOnce(&mut Engine) -> R) -> R {
    let old = ENGINE.with(|engine| {
        let mut engine = engine.borrow_mut();
        let now = generation();
        let is_old = engine.generation != now
            || engine.foreign.iter().any(|(style, children)| !Rc::ptr_eq(&style.children(), children));
        is_old.then(|| std::mem::replace(&mut *engine, Engine { generation: now, ..Engine::default() }))
    });
    if let Some(old) = old {
        HAS_FOREIGN.with(|has| has.set(false));
        forget_last();
        old.cut();
    }
    ENGINE.with(|engine| work(&mut engine.borrow_mut()))
}

/// The kinds of rules an element asks for.
#[derive(Clone, Copy)]
pub(crate) struct Asked {
    pub theme: bool,
    pub parent_theme: bool,
    pub styles: bool,
}

/// The rules of `element`, from its theme, the theme of its templated parent, the styles of the hosts above it (the
/// outermost first) and its own: a set, `None` without one.
pub(crate) fn find(
    element: &StyledElement,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    above: &[StyleHostRef],
    has_own: bool,
) -> Result<(Option<Rc<StyleSet>>, ActivatedRules), OneByOne> {
    let mut own = facts(element);
    let asks = Asks::new(own, theme_number(theme), theme_number(parent_theme), above);
    let list = match asks.as_ref().and_then(last_found) {
        Some(list) => list,
        None => find_joined(element, &mut own, theme, parent_theme, above)?,
    };
    let mut activated = ActivatedRules::new();
    let found = if list.items.is_empty() { None } else { list.resolve(element, &mut activated)? };
    if !has_own {
        return Ok((found, activated));
    }
    let number = element.styles().known().number();
    // Selectors of the other lists were asked meanwhile, and values of setters made.
    own = facts(element);
    let own = part(element, &mut own, number, Role::Own, |making| making.host(&StyleHostRef::Element(element.to_ref())))?;
    let own = own.resolve(element, &mut activated)?;
    own.iter().for_each(|own| own.is_single.set(true));
    Ok((union(found, own), activated))
}

/// The rules of the lists together. `own`: the [facts](Facts) of the element, which are worked out once for a question and handed on from list to list: a
/// list that is known runs no code that is not of the engine. One that has to be made does: a selector that is met for the first time gives the name of the
/// element a number, and a style, a value or a class of a program can do anything, also to the name, the templated parent and the style key. So that list
/// throws the facts away, and works them out for what comes behind it ([`part`]).
#[inline(never)]
fn find_joined(
    element: &StyledElement,
    own: &mut Facts,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    above: &[StyleHostRef],
) -> Found {
    let lists = Lists {
        theme: theme_number(theme),
        parent_theme: theme_number(parent_theme),
        hosts: above.iter().map(|host| host.styles().known().number()).collect(),
    };
    let mut key = (*own, lists);
    let known = with_engine(|engine| engine.joined.get(&key).cloned());
    let found = match known {
        Some(found) => found?,
        None => {
            let before = changes();
            let found = join(element, own, theme, parent_theme, above);
            if changes() != before || key.0.style_key != own.style_key {
                // Code of a style ran and changed one: the next element asks again.
                return Err(OneByOne);
            }
            // A selector that was met for the first time may name this element.
            key.0 = *own;
            let key = Rc::new(key.clone());
            with_engine(|engine| {
                if engine.joined.len() >= 8192 {
                    engine.joined.clear();
                    engine.lists.values_mut().for_each(|of| of.joined.clear());
                }
                let Engine { joined, lists, .. } = engine;
                for number in key.1.numbers() {
                    // One goes with the first of its lists, as the styles of a single control do with it, and stays with the others.
                    push_alive(&mut lists.entry(number).or_default().joined, key.clone(), |keys| keys.retain(|key| joined.contains_key(key)));
                }
                joined.insert(key.clone(), found.clone());
            });
            found?
        }
    };
    if let Some(asks) = Asks::new(key.0, key.1.theme, key.1.parent_theme, above) {
        keep_last(asks, &found);
    }
    Ok(found)
}

impl RuleList {
    fn new(items: Vec<Item>, class: &'static TypeInfo) -> Rc<Self> {
        let open = items.iter().filter_map(|item| if let Item::Open(open) = item { Some(open.clone()) } else { None }).collect();
        Rc::new(Self { items: items.into(), open, class, sets: RefCell::default() })
    }

    /// What an element without styles of its own is given; `None` where its styles are applied one by one.
    pub(crate) fn give(&self, element: &StyledElement) -> Option<Given> {
        if self.items.is_empty() {
            return Some(Given::NothingForItsKind);
        }
        if self.open.is_empty() {
            // Without open styles there is one set, made for the first element.
            if let Some((_, (set, _))) = self.sets.borrow().first() {
                return Some(set.as_ref().map_or(Given::Nothing, |set| Given::Rules(set.clone(), ActivatedRules::new())));
            }
        } else if self.open.len() == self.items.len() && self.open.iter().all(|open| open.above_test.is_some() && open.style.upgrade().is_some()) {
            // Rules that ask for classes above have a rule here exactly where one could match: no activator is made to know.
            let could = self.open.iter().any(|open| {
                open.above.is_none_or(|above| above.holds(element)) && open.above_test.as_ref().is_some_and(|test| test.could_match(element))
            });
            if !could {
                return Some(Given::Nothing);
            }
        }
        let mut activated = ActivatedRules::new();
        let set = self.resolve(element, &mut activated).ok()?;
        Some(set.map_or(Given::Nothing, |set| Given::Rules(set, activated)))
    }

    /// The set of an element: the open styles are matched, in their order.
    fn resolve(&self, element: &StyledElement, activated: &mut ActivatedRules) -> Result<Option<Rc<StyleSet>>, OneByOne> {
        let mut key: SmallVec<[u8; 8]> = SmallVec::new();
        let mut activators: SmallVec<[Option<Rc<dyn IStyleActivator>>; 2]> = SmallVec::new();
        for open in self.open.iter() {
            if open.above.is_some_and(|above| !above.holds(element)) {
                key.push(0);
                continue;
            }
            if let Some(test) = open.above_test.as_ref().filter(|_| open.style.upgrade().is_some()) {
                match test.activator_for(element) {
                    activator @ Some(_) => {
                        key.push(2);
                        activators.push(activator);
                    }
                    None => key.push(0),
                }
                continue;
            }
            let match_ = open.match_for(element);
            key.push(match match_.result() {
                SelectorMatchResult::NeverThisType | SelectorMatchResult::NeverThisInstance => 0,
                SelectorMatchResult::Sometimes => 2,
                SelectorMatchResult::AlwaysThisInstance | SelectorMatchResult::AlwaysThisType => 1,
            });
            if key.last() == Some(&2) {
                activators.push(match_.into_activator());
            }
        }
        if self.open.len() == self.items.len() && key.iter().all(|result| *result == 0) {
            return Ok(None);
        }
        let known = self.sets.borrow().iter().position(|(known, _)| *known == key);
        let at = match known {
            Some(at) => at,
            None => {
                let made = self.make(&key).map_err(|Open| OneByOne)?;
                let mut sets = self.sets.borrow_mut();
                sets.push((key, made));
                sets.len() - 1
            }
        };
        let sets = self.sets.borrow();
        let (_, (set, open)) = &sets[at];
        for (rule, activator) in open.iter().zip(&mut activators) {
            if let Some(activator) = activator.take() {
                activated.push((rule.clone(), activator));
            }
        }
        Ok(set.clone())
    }

    fn make(&self, key: &[u8]) -> Result<RuleSet, Open> {
        let mut results = key.iter();
        let mut rules = Rules::with_capacity(self.items.len());
        let mut activated = SmallVec::new();
        for item in self.items.iter() {
            let open = match item {
                Item::Rule(rule) => {
                    rules.push(rule.clone());
                    continue;
                }
                Item::Open(open) => open,
            };
            let result = *results.next().expect("a result for each open style");
            let Some(style) = open.style.upgrade().filter(|_| result != 0) else { continue };
            let when = match &open.split {
                Some(split) => split.when(result == 1),
                None => (result == 2).then_some(compile::When::Open),
            };
            let Some(rule) = rule(&style, open.type_, when, open.can_share)? else { continue };
            if result == 2 {
                activated.push(rule.clone());
            }
            rules.push(rule);
        }
        Ok((with_engine(|engine| engine.set_of(rules, self.class)), activated))
    }
}

impl OpenStyle {
    fn match_for(&self, element: &StyledElement) -> SelectorMatch {
        let Some(style) = self.style.upgrade() else { return SelectorMatch::NEVER_THIS_TYPE };
        if let Some(style) = style.downcast_ref::<Style>() {
            return match &self.split {
                Some(split) => split.match_for(style, element),
                None => style.match_for(element, || self.is_own),
            };
        }
        let query = style.downcast_ref::<ContainerQuery>();
        query.map_or(SelectorMatch::NEVER_THIS_TYPE, |query| query.match_for(element, self.is_own))
    }
}

/// Whether the original gives an instance of the style to more than one element.
fn can_share(style: &StyleBase) -> bool {
    !style.downcast_ref::<Style>().and_then(Style::selector).is_some_and(|selector| selector.node::<super::OrSelector>().is_some())
}

/// The rules of the lists above an element, in the order their frames would be added in.
fn join(
    element: &StyledElement,
    own: &mut Facts,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    above: &[StyleHostRef],
) -> Found {
    let mut parts: SmallVec<[Rc<RuleList>; 6]> = SmallVec::new();
    let mut add = |list: Rc<RuleList>| parts.push(list);
    if let Some(theme) = theme {
        add(part(element, own, theme.known().number(), Role::Theme, |making| making.theme(theme, FrameType::Theme, &mut Vec::new()))?);
    }
    if let Some(theme) = parent_theme {
        let of = FrameType::TemplatedParentTheme;
        add(part(element, own, theme.known().number(), Role::ParentTheme, |making| making.theme(theme, of, &mut Vec::new()))?);
    }
    for host in above {
        add(part(element, own, host.styles().known().number(), Role::Host, |making| making.host(host))?);
    }
    if parts.len() > 1 {
        parts.retain(|part| !part.items.is_empty());
    }
    if parts.len() == 1 {
        return Ok(parts.remove(0));
    }
    let mut all = Vec::with_capacity(parts.iter().map(|part| part.items.len()).sum());
    parts.iter().for_each(|part| all.extend(part.items.iter().cloned()));
    Ok(RuleList::new(all, element.get_type()))
}

/// The rules one list has for an element with the facts `own`, which are worked out anew where the list has to be made.
fn part(element: &StyledElement, own: &mut Facts, list: u32, role: Role, make: impl FnOnce(&mut Making) -> Result<(), Open>) -> Found {
    let key = *own;
    // A list made without reading the name or the templated parent of an element is kept without them.
    let known = with_engine(|engine| {
        let of = engine.lists.get(&list)?;
        let kept = [0, compile::READ_PARENT, compile::READ_NAME, compile::READ_ALL].into_iter().filter(|keep| of.ways & way(role, *keep) != 0);
        kept.into_iter().find_map(|keep| of.parts.get(&(key.keeping(keep), keep, role)).cloned())
    });
    if let Some(found) = known {
        return found;
    }
    let before = changes();
    let reading = compile::begin_reading();
    let mut making = Making { element, list, is_own: role == Role::Own, items: Vec::new(), foreign: Vec::new(), themes: Vec::new() };
    let made = make(&mut making);
    let counted = compile::end_reading(reading);
    // Styles of other code can read anything of the element.
    let read = if role == Role::Own || !making.foreign.is_empty() { compile::READ_ALL } else { counted };
    let after = facts(element);
    *own = after;
    if changes() != before || after.style_key != key.style_key {
        return Err(OneByOne);
    }
    with_engine(|engine| {
        let found = match made {
            Ok(()) => Ok(RuleList::new(making.items, element.get_type())),
            Err(Open) => Err(OneByOne),
        };
        for foreign in making.foreign {
            HAS_FOREIGN.with(|has| has.set(true));
            if !engine.foreign.iter().any(|(known, _)| Rc::ptr_eq(known, &foreign.0)) {
                engine.foreign.push(foreign);
            }
        }
        for theme in making.themes {
            let of = &mut engine.of_list(theme).based_on;
            if theme != list && !of.contains(&list) {
                of.push(list);
            }
        }
        let of = engine.of_list(list);
        of.ways |= way(role, read);
        of.parts.insert((after.keeping(read), read, role), found.clone());
        found
    })
}

/// The bit in [`OfList::ways`] for lists of this role that were made reading `read`.
#[inline]
fn way(role: Role, read: u8) -> u16 {
    1 << (role as u16 * u16::from(compile::READ_ALL + 1) + u16::from(read))
}

#[inline]
fn element_name(element: &StyledElement) -> u32 {
    element.with_name(|name| name.map_or(0, names::element_name))
}

#[inline]
fn parent(element: &StyledElement) -> Option<Ref<StyledElement>> {
    element.templated_parent().and_then(|parent| parent.cast::<StyledElement>())
}

impl Facts {
    /// The facts with only those of `keep` ([`compile::READ_NAME`], [`compile::READ_PARENT`]) besides the kind.
    #[inline]
    fn keeping(mut self, keep: u8) -> Self {
        if keep & compile::READ_NAME == 0 {
            self.name = 0;
        }
        if keep & compile::READ_PARENT == 0 {
            self.parent_name = 0;
            self.parent_key = 0;
        }
        self
    }
}

fn facts(element: &StyledElement) -> Facts {
    #[cfg(test)]
    FACTS_ASKED.set(FACTS_ASKED.get() + 1);
    let (parent_key, parent_name) = match parent(element) {
        Some(parent) => (parent.style_key() as *const TypeInfo as usize, element_name(&parent)),
        None => (0, 0),
    };
    Facts {
        style_key: element.style_key() as *const TypeInfo as usize,
        class: element.get_type() as *const TypeInfo as usize,
        name: element_name(element),
        parent_name,
        parent_key,
    }
}

/// Says of a style, and of what is nested in it, that it is in a list: a change of any of them is a change of the list.
pub(super) fn mark(style: &dyn IStyle, list: u32) {
    if let Some(object) = style.as_object() {
        if let Some(styles) = object.downcast_ref::<Styles>() {
            if styles.known().list() == list {
                return;
            }
            styles.known().join(list);
            return styles.snapshot().iter().for_each(|style| mark(&**style, list));
        }
        if let Some(base) = object.downcast_ref::<StyleBase>() {
            if base.known().list() == list {
                return;
            }
            base.known().join(list);
            return base.made_children(&mut |child| mark(child, list));
        }
    }
    style.children().iter().for_each(|child| mark(&**child, list));
}

/// The styles of a host tell every change from now on, with what is nested in them.
fn watch(styles: &Styles) {
    let list = styles.known().number();
    // One that is marked has every style marked: what came to it since was marked then.
    if styles.known().list() != list {
        styles.known().join(list);
        styles.snapshot().iter().for_each(|style| mark(&**style, list));
    }
}

/// A style left its list, with what is nested in it.
pub(super) fn unmark(style: &dyn IStyle) {
    if let Some(object) = style.as_object() {
        if let Some(base) = object.downcast_ref::<StyleBase>() {
            if base.known().leave() {
                base.made_children(&mut |child| unmark(child));
            }
            return;
        }
        if object.downcast_ref::<Styles>().is_some_and(|styles| !styles.known().leave()) {
            return;
        }
    }
    style.children().iter().for_each(|child| unmark(&**child));
}

/// Collects the rules of an element, in the order their frames would be added in.
struct Making<'a> {
    element: &'a StyledElement,
    list: u32,
    is_own: bool,
    items: Vec<Item>,
    foreign: Vec<Foreign>,
    /// The themes that the theme is based on.
    themes: Vec<u32>,
}

impl Making<'_> {
    fn host(&mut self, host: &StyleHostRef) -> Result<(), Open> {
        let styles = host.styles();
        debug_assert_eq!(styles.known().number(), self.list);
        watch(&styles);
        self.candidates(styles.candidates(self.element), Some(host), FrameType::Style)
    }

    /// `StyledElement::apply_control_theme_visited`.
    fn theme(&mut self, theme: &ControlTheme, type_: FrameType, visited: &mut Vec<usize>) -> Result<(), Open> {
        let address = theme as *const ControlTheme as usize;
        if visited.contains(&address) {
            return Ok(());
        }
        visited.push(address);
        let list = theme.known().number();
        if theme.known().list() != list {
            theme.known().join(list);
            theme.made_children(&mut |child| mark(child, list));
        }
        self.themes.push(list);
        if let Some(based_on) = theme.based_on() {
            self.theme(&based_on, type_, visited)?;
        }
        let target = theme.target_type().ok_or(Open)?;
        if !theme.has_setters_or_animations() {
            theme.note_rules();
        }
        if type_ == FrameType::Theme
            && theme.has_setters_or_animations()
            && target.is_assignable_from(self.element.style_key())
        {
            self.rule(theme, type_, None, true)?;
        }
        let element = self.element;
        // Nested styles that are data in a table become objects where they match.
        let matched = theme.source().and_then(|source| {
            source.matching(theme, element, &mut |style, matched, can_share| {
                match matched {
                    Matched::When(when) => return self.rule(style, type_, when, can_share),
                    Matched::Split(split) => {
                        let style = style.to_ref().upcast::<StyleBase>().downgrade();
                        let open = OpenStyle { style, above: None, type_, is_own: false, above_test: None, split: Some(split), can_share };
                        self.items.push(Item::Open(Rc::new(open)));
                    }
                    Matched::Open => self.open(style, type_),
                }
                Ok(())
            })
        });
        if let Some(matched) = matched {
            return matched;
        }
        if theme.has_children() {
            self.candidates(theme.children().candidates(self.element), None, type_)?;
        }
        Ok(())
    }

    fn candidates(
        &mut self,
        styles: StyleCandidates<'_>,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> Result<(), Open> {
        for style in styles {
            self.style(&style, host, type_)?;
        }
        Ok(())
    }

    /// `StyledElement::apply_style`.
    fn style(&mut self, style: &Rc<dyn IStyle>, host: Option<&StyleHostRef>, type_: FrameType) -> Result<(), Open> {
        let Some(object) = style.as_object() else {
            let children = style.children();
            self.foreign.push((style.clone(), children.clone()));
            children.iter().for_each(|child| mark(&**child, self.list));
            return self.candidates(style.children_for_target(self.element), host, type_);
        };
        if let Some(own) = object.downcast_ref::<Style>() {
            self.own_style(own, host, type_)?;
            if !own.has_children() {
                return Ok(());
            }
        } else if let Some(query) = object.downcast_ref::<ContainerQuery>() {
            if !query.has_children() {
                return Ok(());
            }
            self.open(query, type_);
        }
        self.candidates(style.children_for_target(self.element), host, type_)
    }

    /// `Style::try_attach_checked`.
    fn own_style(&mut self, style: &Style, host: Option<&StyleHostRef>, type_: FrameType) -> Result<(), Open> {
        if !style.has_setters_or_animations() {
            style.note_rules();
            return Ok(());
        }
        let parent = style.parent();
        let matched = match style.selector() {
            Some(selector) => compile::evaluate(&selector, self.element, false, parent.as_deref()),
            None if !host.and_then(StyleHostRef::as_element).is_some_and(|host| std::ptr::eq::<StyledElement>(&**host, self.element)) => {
                return Ok(());
            }
            None if parent.is_some_and(|parent| parent.is::<ContainerQuery>()) => Err(Open),
            None => Ok((SelectorMatchResult::AlwaysThisInstance, None)),
        };
        match matched {
            Ok((result, _)) if result < SelectorMatchResult::Sometimes => Ok(()),
            Ok((_, when)) => self.rule(style, type_, when, can_share(style)),
            Err(Open) => {
                self.open(style, type_);
                Ok(())
            }
        }
    }

    fn open(&mut self, style: &StyleBase, type_: FrameType) {
        let selector = style.downcast_ref::<Style>().and_then(Style::selector);
        let above = selector.as_ref().and_then(Above::of);
        let above_test = selector.as_ref().filter(|_| style.parent().is_none()).and_then(above::AboveTest::of);
        let split = match selector.as_ref().map(|selector| Split::of(selector, self.element, style.parent().as_deref())) {
            Some(Ok(None)) => return,
            Some(Ok(split)) => split,
            Some(Err(Open)) | None => None,
        };
        let can_share = can_share(style);
        self.items.push(Item::Open(Rc::new(OpenStyle { style: style.to_ref().downgrade(), above, type_, is_own: self.is_own, above_test, split, can_share })));
    }

    fn rule(&mut self, style: &StyleBase, type_: FrameType, when: Option<compile::When>, can_share: bool) -> Result<(), Open> {
        self.items.extend(rule(style, type_, when, can_share)?.map(Item::Rule));
        Ok(())
    }
}

/// The rule of a style for the elements it matches like this, `None` when it gives nothing.
fn rule(style: &StyleBase, type_: FrameType, when: Option<compile::When>, can_share: bool) -> Result<Option<Rc<Rule>>, Open> {
    style.load_setters();
    style.note_rules();
    if !style.has_setters_or_animations() && !style.is::<ContainerQuery>() {
        return Ok(None);
    }
    let (now, setters) = (generation(), style.setters().snapshot());
    // The style may have been given other setters while elements have those from before.
    let is_current = |rule: &Rc<Rule>| rule.generation == now && Rc::ptr_eq(&rule.setters, &setters);
    let is_it = |rule: &Rc<Rule>| rule.type_ == type_ && rule.when == when && is_current(rule);
    // Nearly every style has one rule, which it knows; others are in the engine.
    let own = style.rule().get().and_then(|rule| rule.upgrade()).filter(is_current);
    if own.as_ref().is_some_and(is_it) {
        return Ok(own);
    }
    let place = style as *const StyleBase as usize;
    if own.is_some() {
        let known = with_engine(|engine| engine.rules.get(&place)?.iter().filter_map(Weak::upgrade).find(is_it));
        if known.is_some() {
            return Ok(known);
        }
    }
    let rule = Rc::new(make_rule(style, type_, when, can_share)?);
    if own.is_none() {
        style.rule().set(Some(Rc::downgrade(&rule)));
    } else {
        with_engine(|engine| engine.rules.entry(place).or_default().push(Rc::downgrade(&rule)));
    }
    Ok(Some(rule))
}

fn make_rule(style: &StyleBase, type_: FrameType, when: Option<compile::When>, can_share: bool) -> Result<Rule, Open> {
    // The animations run at each element while the rule is on there (`property_store::style_part::RuleAnimations`).
    let animations = style.has_animations().then(|| style.animations().snapshot().iter().cloned().collect());
    // What every element is given that the style always matches is what the first was given.
    let shared = if when.is_none() && can_share { style.shared_entries(type_) } else { None };
    let setters = style.setters().snapshot();
    let (shared, instance) = shared.map_or((None, None), |(entries, instance)| (Some(entries), Some(instance)));
    let count = shared.as_ref().map_or(setters.len(), |shared| shared.len());
    let priority = if when.is_some() { BindingPriority::StyleTrigger } else { BindingPriority::Style };
    let mut entries: Vec<RuleEntry> = Vec::with_capacity(count);
    for at in 0..count {
        let entry = match &shared {
            Some(shared) => Some(shared[at].clone()),
            None => setters[at].clone().shared_entry(),
        };
        let (property, kind) = match entry {
            Some(entry) => {
                let property = entry.property();
                let value = entry.get_value_boxed().ok_or(Open)?;
                let plain = value.value_type_id() == property.property_type() && set::can_be_plain(property);
                (property, EntryKind::Shared(Winner::new(property, entry, value, priority, plain)))
            }
            None => {
                let setter = setters[at].clone().as_shared_setter().ok_or(Open)?;
                let property = setter.property().ok_or(Open)?;
                let is_own = !setter.is_plain()
                    && !property.is_direct()
                    && setter.target().is_none()
                    && crate::ClassBindingManager::is_classes_binding_property(property).is_none();
                if !is_own {
                    return Err(Open);
                }
                (property, EntryKind::Own(setter))
            }
        };
        if entries.iter().any(|known| known.property.id() == property.id()) {
            // The error is that of the frame.
            return Err(Open);
        }
        entries.push(RuleEntry { property, kind });
    }
    Ok(Rule {
        style: style.to_ref().downgrade(),
        type_,
        priority,
        rank: FramePriority::new(priority, type_),
        when,
        entries: entries.into(),
        setters,
        generation: generation(),
        shared: instance,
        animations,
    })
}

/// The rules of both: one kind of frames is added to an element that has others.
pub(crate) fn union(one: Option<Rc<StyleSet>>, other: Option<Rc<StyleSet>>) -> Option<Rc<StyleSet>> {
    let (Some(one), Some(other)) = (&one, &other) else { return one.or(other) };
    // A set with the styles of one element is not remembered by the sets of others, but remembers them.
    let is_single = one.is_single.get() || other.is_single.get();
    let (keeper, beside) = if other.is_single.get() { (other, one) } else { (one, other) };
    if let Some(known) = keeper.known_with(beside) {
        return Some(known);
    }
    let rules = one.rules.iter().chain(other.rules.iter()).cloned().collect();
    let set = with_engine(|engine| {
        let set = engine.set_of(rules, one.class).expect("there are rules");
        engine.link(keeper, &set);
        set
    });
    set.is_single.set(is_single || set.is_single.get());
    keeper.remember_with(beside, set.clone());
    Some(set)
}

/// The set for an element that had `before`: the kinds of rules that stay came before those that are new. `removed`: the
/// kinds that were taken off in between, a bit for each.
pub(crate) fn in_batches(set: &Rc<StyleSet>, before: &StyleSet, removed: u8) -> Rc<StyleSet> {
    let new = set.kinds & !(before.kinds & !removed);
    if new == 0 && before.batches == 0 || new == set.kinds {
        // All came together, or nothing is left of what was there.
        return set.in_batches(0);
    }
    let mut stays: SmallVec<[(u8, FrameType); 3]> = SmallVec::new();
    let mut is_new: SmallVec<[FrameType; 3]> = SmallVec::new();
    for type_ in [FrameType::Style, FrameType::TemplatedParentTheme, FrameType::Theme] {
        if !set.has_kind(type_) {
            continue;
        }
        if new >> type_ as u8 & 1 == 0 {
            stays.push((set::batch_of(before.batches, type_), type_));
        } else {
            is_new.push(type_);
        }
    }
    let mut known: SmallVec<[u8; 3]> = stays.iter().map(|(batch, _)| *batch).collect();
    known.sort_unstable();
    known.dedup();
    let mut batches = 0;
    for (batch, type_) in &stays {
        batches |= (known.iter().position(|known| known == batch).expect("a known batch") as u8) << (2 * *type_ as u8);
    }
    for type_ in is_new {
        batches |= (known.len() as u8) << (2 * type_ as u8);
    }
    if batches != set.batches && !set.has_links() {
        with_engine(|engine| engine.link(set, set));
    }
    set.in_batches(batches)
}

/// The set without the rules of a kind.
pub(crate) fn without(set: &Rc<StyleSet>, type_: FrameType) -> Option<Rc<StyleSet>> {
    if let Some(known) = set.known_without(type_) {
        return known;
    }
    let rules = set.rules.iter().filter(|rule| rule.type_ != type_).cloned().collect();
    let rest = with_engine(|engine| {
        let rest = engine.set_of(rules, set.class);
        if !set.has_links() {
            engine.link(set, set);
        }
        // An element that loses its styles has the rest only until its theme goes too. Where no other one keeps it, as below styles that a single control
        // brings, the next element would have it made again.
        if let Some(rest) = rest.as_ref().filter(|rest| !rest.has_links()) {
            engine.link(rest, rest);
            rest.stay();
        }
        rest
    });
    if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, set)) {
        set.remember_without(type_, rest.clone());
    }
    rest
}

/// The set without the rules of some styles.
pub(crate) fn without_styles(set: &Rc<StyleSet>, styles: &[Ref<StyleBase>]) -> Option<Rc<StyleSet>> {
    let goes = |rule: &Rc<Rule>| styles.iter().any(|style| rule.style.points_to(style));
    if !set.rules.iter().any(goes) {
        return Some(set.clone());
    }
    let rules = set.rules.iter().filter(|rule| !goes(rule)).cloned().collect();
    with_engine(|engine| engine.set_of(rules, set.class))
}

/// Has a change of the classes of a templated parent restyle a part of its template.
pub(crate) struct ParentClasses {
    element: WeakRef<FerroObject>,
    classes: Classes,
    token: Cell<u64>,
    /// The classes the rules of the element ask for ([`StyleSet::asked_of_parent`]).
    asked: Cell<Mask>,
    /// For an element that became a part of another control: the kinds of rules it had before, a bit for each, go on asking the control they came with.
    former: Option<Box<(u8, Rc<ParentClasses>)>>,
}

impl ParentClasses {
    fn new(element: WeakRef<FerroObject>, classes: Classes, former: Option<Box<(u8, Rc<ParentClasses>)>>) -> Rc<Self> {
        let made = Rc::new(Self { element, classes, token: Cell::new(0), asked: Cell::new(Mask::MAX), former });
        made.token.set(made.classes.add_changed_listener(made.clone()));
        made
    }

    /// What listens for an element with the rules of `set`: `before`, where it is the same. `kept`: the kinds of rules that it had before, a bit for each.
    pub fn for_element(element: &StyledElement, set: &StyleSet, before: Option<Rc<Self>>, kept: u8) -> Option<Rc<Self>> {
        let listens = Self::listening(element, set, before, kept)?;
        // One that became a part of another control is told of every class: two controls have a say in its rules.
        listens.asked.set(if listens.former.is_some() { Mask::MAX } else { set.asked_of_parent() });
        Some(listens)
    }

    fn listening(element: &StyledElement, set: &StyleSet, before: Option<Rc<Self>>, kept: u8) -> Option<Rc<Self>> {
        let parent = element.templated_parent().and_then(|parent| parent.cast::<StyledElement>());
        let now = parent.as_ref().map(|parent| parent.classes());
        let Some(before) = before else { return Some(Self::new(element.to_weak(), now?, None)) };
        let is_former = now.as_ref().is_some_and(|now| !now.ptr_eq(&before.classes));
        if !is_former && before.former.as_ref().is_none_or(|former| former.0 & !kept == 0) {
            return Some(before);
        }
        let asks = |rule: &&Rc<Rule>| {
            let mut asks = false;
            rule.when.iter().for_each(|when| when.tests(&mut |is_parent, _| asks |= is_parent));
            asks && kept >> rule.type_ as u8 & 1 != 0
        };
        let kinds = set.rules.iter().filter(asks).fold(0, |kinds, rule| kinds | 1 << rule.type_ as u8);
        let classes = now.unwrap_or_else(|| before.classes.clone());
        let former = if is_former { Some((kinds, before.clone())) } else { before.former.as_ref().map(|former| (former.0 & kinds, former.1.clone())) };
        let former = former.filter(|(kinds, _)| *kinds != 0).map(Box::new);
        if !is_former || former.is_none() {
            before.stop_alone();
        }
        Some(Self::new(element.to_weak(), classes, former))
    }

    /// The classes that a rule of the element asks.
    fn of(&self, rule: &Rule) -> &Classes {
        match self.former.as_deref() {
            Some((kinds, former)) if kinds >> rule.type_ as u8 & 1 != 0 => former.of(rule),
            _ => &self.classes,
        }
    }

    /// The classes, where all rules of the element ask those of one control.
    pub fn only(&self) -> Option<&Classes> {
        self.former.is_none().then_some(&self.classes)
    }

    fn stop_alone(&self) {
        self.classes.remove_listener(self.token.get());
    }

    pub fn stop(&self) {
        self.stop_alone();
        if let Some(former) = self.former.as_deref() {
            former.1.stop();
        }
    }
}

impl IClassesChangedListener for ParentClasses {
    /// Only a class that a rule of the element asks for can change what it has. While somebody is on the way to another state each is told, as it may be this
    /// element, which takes in what happens meanwhile.
    fn changed(&self, change: &ClassChange<'_>) {
        let asked = self.asked.get();
        let asks = |class: Option<u32>| class.is_some_and(|class| asked & bit(class) != 0) || crate::property_store::is_one_going();
        if asked != Mask::MAX && change.class().is_some_and(|class| !asks(class)) {
            return;
        }
        #[cfg(test)]
        PARTS_TOLD.set(PARTS_TOLD.get() + 1);
        if let Some(element) = self.element.upgrade() {
            element.values().parent_classes_changed(&element, change);
        }
    }
}

/// The state of an element in a set, by its classes, those of the templated parent the set was applied with, and what
/// its activators say, a bit for each open rule.
pub(crate) fn state(set: &Rc<StyleSet>, owner: &FerroObject, parent: Option<&ParentClasses>, open: SmallVec<[u64; 1]>) -> StateRef {
    #[cfg(test)]
    STATES_ASKED.set(STATES_ASKED.get() + 1);
    let element = owner.downcast_ref::<StyledElement>().filter(|_| !set.asked().is_none());
    let own = element.and_then(StyledElement::classes_if_created);
    debug_assert!(own.is_some() || !element.is_some_and(StyledElement::has_unlisted_class), "a set that asks for a class has the list made");
    let parent = parent.filter(|_| set.asks_parent());
    let mut key = Key { open, ..Key::default() };
    let mut is_twice = parent.is_some_and(|parent| parent.former.is_some());
    for (is_parent, classes) in [(false, own), (true, parent.map(|parent| &parent.classes))] {
        if let Some(classes) = classes {
            let (mask, has_twice) = classes.mask_for(if is_parent { u64::MAX } else { set.asked().marks });
            is_twice |= has_twice;
            set.add_classes(&mut key, is_parent, mask, &classes.high());
        }
    }
    let state = if !is_twice {
        set.state(key)
    } else {
        set.state_by_tests(&key.open, &|rule, is_parent, test: &ClassTest| {
            let classes = if is_parent { parent.map(|parent| parent.of(rule)) } else { own };
            classes.is_some_and(|classes| test.is_met_by(&classes.snapshot()))
        })
    };
    #[cfg(feature = "language-binding")]
    let state = found::complete(state, owner);
    state
}
