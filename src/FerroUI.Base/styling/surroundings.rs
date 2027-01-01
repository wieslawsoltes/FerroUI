//! What an element has above it that decides how it looks when it comes into a tree: the root, the hosts whose styles have rules, those that may have
//! resources, and the control themes of the classes. It is the same for all elements with the same hosts above them, so they share one record of it, and
//! two elements with one record find the same resources above them (`shared_lookups::Place`; docs/dotnet-architecture.md, section 3.7; the laws:
//! `formal/FerroLean/Src/FerroUIBase/Surroundings.lean`).
//!
//! An element keeps the number of its record in a word ([`Place`]), and the record of a parent answers for each child that comes: it is the parent's own
//! one where the parent is no host. Whoever has a number, all above it have one and know that they were asked, so an element that moves has those below it
//! forget theirs; where they are many, a count of the moves does it for all elements at once. Not upstream: there each element that is attached walks up to
//! the root, once for the root, once for the hosts of styles and once through the dictionaries for its control theme.

use super::{ControlTheme, IStyleHost, StyleHostRef};
use crate::controls::resource_answers_version;
use crate::language_binding::TreePlaces;
use crate::{Ref, StyledElement, TypeInfo, WeakRef};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub(crate) struct Surroundings {
    /// The host the record was made for, which is the nearest one; none for what has nobody above it. It keeps the address of a host for the record.
    host: Option<WeakHost>,
    kind: Kind,
    root: Option<WeakRef<StyledElement>>,
    /// The hosts with rules, the outermost first, and the numbers of their lists of styles.
    hosts: SmallVec<[WeakHost; 2]>,
    lists: SmallVec<[u32; 5]>,
    /// One of the lists had nothing for elements of some kinds when the record was made (`Styles::speaks_to`).
    has_silent: bool,
    themes: RefCell<Themes>,
}

/// The control themes found for the style keys of elements without resources of their own.
#[derive(Default)]
struct Themes {
    /// The number of the last change of resources they were found after.
    version: u64,
    found: FxHashMap<usize, Option<WeakRef<ControlTheme>>>,
}

#[derive(Clone)]
enum WeakHost {
    Element(WeakRef<StyledElement>),
    Other(Weak<dyn IStyleHost>),
}

impl WeakHost {
    fn of(host: &StyleHostRef) -> Self {
        match host {
            StyleHostRef::Element(element) => Self::Element(element.downgrade()),
            StyleHostRef::Other(host) => Self::Other(Rc::downgrade(host)),
        }
    }

    fn upgrade(&self) -> Option<StyleHostRef> {
        match self {
            Self::Element(element) => element.upgrade().map(StyleHostRef::Element),
            Self::Other(host) => host.upgrade().map(StyleHostRef::Other),
        }
    }

    fn is_gone(&self) -> bool {
        self.upgrade().is_none()
    }
}

/// What makes a host one: a record is made for each combination it has been one with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kind {
    pub is_root: bool,
    pub has_styles: bool,
    pub has_resources: bool,
}

impl Kind {
    pub fn is_host(self) -> bool {
        self.is_root || self.has_styles || self.has_resources
    }
}

/// The number of a record, for as long as nothing moves.
#[derive(Clone, Copy)]
pub(crate) struct Number(u32);

/// What an element keeps: the count of moves it saw last, the number of its record, and whether somebody below asked through it. In the same word, as a
/// field of its own would cost every element eight bytes (`element_size_tests` of `ferroui-controls`): whether resources are heard at the element or below
/// it (`StyledElement::hear_resources`), whether it is empty without a list of classes that says so (`StyledElement::set_pseudo_class`), and the two marks a
/// binding reads there ([`TreePlaces::tree_marks`]).
pub(crate) struct Place(Cell<u64>);

/// The last number an element keeps.
const NUMBER: u64 = 0x7fff;
const HAS_ASKED_BELOW: u64 = 1 << 15;
const HAS_ASKED_APART: u64 = 1 << 16;
const HEARS_RESOURCES: u64 = 1 << 17;
const ABOVE_KNOWN: u64 = (TreePlaces::ABOVE_KNOWN as u64) << (8 * Place::MARKS);
const ROOT: u64 = (TreePlaces::ROOT as u64) << (8 * Place::MARKS);
const EMPTY_UNLISTED: u64 = 1 << 20;
const HAS_SHARED_ANSWER: u64 = 1 << 21;
/// What does not go with the record.
const KEPT: u64 = HEARS_RESOURCES | ABOVE_KNOWN | ROOT | EMPTY_UNLISTED | HAS_SHARED_ANSWER;
/// The count of moves is in the bits above, which are 40.
const COUNT_AT: u32 = 24;
const _: () = assert!((NUMBER | HAS_ASKED_BELOW | HAS_ASKED_APART) & KEPT == 0 && KEPT.count_ones() == 5 && KEPT < 1 << COUNT_AT);

/// Who has a record through an element whose own one was forgotten.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    Nobody,
    /// Some of those that inherit from it.
    Below,
    /// Somebody else, whose styling parent it is.
    Apart,
}

impl Place {
    /// The byte of the word with the marks for a binding.
    pub const MARKS: usize = 2;

    pub const fn new() -> Self {
        const { assert!(cfg!(target_endian = "little"), "a binding reads the marks in the third byte") };
        Self(Cell::new(0))
    }

    pub fn mark_root(&self) {
        self.0.set(self.0.get() | ROOT);
    }

    #[inline]
    pub fn mark_shared_answer(&self) {
        self.0.set(self.0.get() | HAS_SHARED_ANSWER);
    }

    /// The binding does not know what is above the element any more. Whether it did.
    #[inline]
    pub fn take_above_known(&self) -> bool {
        let word = self.0.get();
        if word & ABOVE_KNOWN == 0 {
            return false;
        }
        self.0.set(word & !ABOVE_KNOWN);
        true
    }

    #[inline]
    pub fn is_empty_unlisted(&self) -> bool {
        self.0.get() & EMPTY_UNLISTED != 0
    }

    #[inline]
    pub fn set_empty_unlisted(&self, is_empty: bool) {
        self.0.set(if is_empty { self.0.get() | EMPTY_UNLISTED } else { self.0.get() & !EMPTY_UNLISTED });
    }

    #[inline]
    pub fn hears_resources(&self) -> bool {
        self.0.get() & HEARS_RESOURCES != 0
    }

    /// Whether they were heard before.
    #[inline]
    pub fn hear_resources(&self) -> bool {
        self.0.replace(self.0.get() | HEARS_RESOURCES) & HEARS_RESOURCES != 0
    }

    /// The number of the record, where nothing moved since it was kept.
    #[inline]
    pub fn number(&self) -> Option<Number> {
        let word = self.0.get();
        (word >> COUNT_AT == MOVES.get()).then_some(Number((word & NUMBER) as u32))
    }

    /// A number the word has no room for is not kept, and the element asks again the next time. There are so many records only where that many hosts, none of
    /// which had one, are above each other (`tidy`), and those above an element have lower numbers: who keeps one has nobody above it that does not.
    #[inline]
    pub fn keep(&self, number: Number) {
        let number = u64::from(number.0);
        if number <= NUMBER {
            self.0.set(MOVES.get() << COUNT_AT | self.0.get() & KEPT | number);
        }
    }

    /// Somebody has its record through this element, which has one: when this one's is another, that one's is. Whoever inherits from the element is
    /// found from there.
    #[inline]
    pub fn asked(&self, inherits: bool) {
        self.0.set(self.0.get() | if inherits { HAS_ASKED_BELOW } else { HAS_ASKED_APART });
    }

    /// Forgets the record: something else may be above the element. Says who has one through it, which has to be forgotten as well.
    #[inline]
    pub fn forget(&self) -> Asked {
        let word = self.0.replace(self.0.get() & KEPT);
        if word & (HAS_ASKED_BELOW | HAS_ASKED_APART) == 0 || word >> COUNT_AT != MOVES.get() {
            Asked::Nobody
        } else if word & HAS_ASKED_APART == 0 {
            Asked::Below
        } else {
            Asked::Apart
        }
    }
}

impl Place {
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn drop_slow(&self, word: u64) {
        if word & HAS_SHARED_ANSWER != 0 {
            crate::controls::element_answers_changed();
        }
        // What is below an element that goes has nobody above it from here on.
        if word & (HAS_ASKED_BELOW | HAS_ASKED_APART) != 0 && self.forget() != Asked::Nobody {
            all_moved();
        }
    }
}

impl Drop for Place {
    #[inline]
    fn drop(&mut self) {
        let word = self.0.get();
        if word & (HAS_ASKED_BELOW | HAS_ASKED_APART | HAS_SHARED_ANSWER) != 0 {
            self.drop_slow(word);
        }
    }
}

/// Everybody forgets the record: where too many have one through an element that moved, or not all of them can be found.
pub(crate) fn all_moved() {
    MOVES.set(MOVES.get() + 1);
}

struct Table {
    /// The record with the number n is the nth, from 0.
    records: RefCell<Vec<Rc<Surroundings>>>,
    /// The last record for a host, by the number of the record above it and its address.
    by_host: RefCell<FxHashMap<(u32, usize), u32>>,
    /// With so many records those of hosts that are gone are looked for.
    limit: Cell<usize>,
}

/// More records than this are those of hosts that come and go.
const MOST: usize = 4096;
const FIRST_LIMIT: usize = 64;

crate::ferro_thread_local! {
    /// Counts the moves that concern everybody ([`all_moved`]): a number is one as long as the count is the same. The word of an element has room for 2^40 of
    /// them. From there on the count in it is never this one, so nobody keeps a number and each question is answered anew.
    static MOVES: Cell<u64> = const { Cell::new(1) };
    /// A record is of a host that is no element and had no styles yet: it does not have the number of the list that comes.
    static IS_OPEN: Cell<bool> = const { Cell::new(false) };
    static TABLE: Table = Table {
        records: RefCell::new(Vec::new()),
        by_host: RefCell::new(FxHashMap::default()),
        limit: Cell::new(FIRST_LIMIT),
    };
}

/// A host began or stopped to have styles or rules: the records are made anew.
pub(crate) fn hosts_changed() {
    let _ = TABLE.try_with(Table::forget);
}

impl Table {
    fn forget(&self) {
        all_moved();
        IS_OPEN.set(false);
        let gone = (self.records.take(), self.by_host.take());
        drop(gone);
    }
}

/// Whether rules in a list no record has the number of may concern one.
pub(crate) fn is_open() -> bool {
    IS_OPEN.get()
}

/// Makes room, before an element that has no record looks for one: nobody holds a number then.
#[inline]
pub(crate) fn tidy() {
    TABLE.with(|table| {
        let count = table.records.borrow().len();
        if count >= table.limit.get() {
            let is_full = count >= MOST || table.records.borrow().iter().any(|record| record.host.as_ref().is_some_and(WeakHost::is_gone));
            if is_full {
                table.forget();
            }
            table.limit.set(if is_full { FIRST_LIMIT } else { (count * 2).min(MOST) });
        }
    });
}

/// The record with a number.
#[inline]
pub(crate) fn get(number: Number) -> Rc<Surroundings> {
    TABLE.with(|table| table.records.borrow()[number.0 as usize].clone())
}

/// Whether the record with a number is the one a reference is to, which keeps its address from being that of another one.
#[inline]
pub(crate) fn is(number: Number, record: &Weak<Surroundings>) -> bool {
    TABLE.with(|table| std::ptr::eq(Rc::as_ptr(&table.records.borrow()[number.0 as usize]), record.as_ptr()))
}

/// The record of what has nobody above it.
pub(crate) fn of_nobody() -> Number {
    known(None, 0, Kind { is_root: false, has_styles: false, has_resources: false }).unwrap_or_else(|| {
        let nobody = Surroundings {
            host: None,
            kind: Kind { is_root: false, has_styles: false, has_resources: false },
            root: None,
            hosts: SmallVec::new(),
            lists: SmallVec::new(),
            has_silent: false,
            themes: RefCell::default(),
        };
        add(None, 0, nobody)
    })
}

/// The record of what is below a host that is no element, and `above` it.
pub(crate) fn below_other(host: &Rc<dyn IStyleHost>, above: Number) -> Number {
    let kind = Kind { is_root: false, has_styles: host.is_styles_initialized(), has_resources: true };
    if !kind.has_styles {
        IS_OPEN.set(true);
    }
    let address = Rc::as_ptr(host).cast::<()>() as usize;
    known(Some(above), address, kind).unwrap_or_else(|| add(Some(above), address, Surroundings::below(&StyleHostRef::Other(host.clone()), kind, &get(above))))
}

/// The record of what is below an element that is a host, and has `above` it.
pub(crate) fn below_element(element: &StyledElement, kind: Kind, above: Number) -> Number {
    let address = std::ptr::from_ref(element) as usize;
    known(Some(above), address, kind).unwrap_or_else(|| add(Some(above), address, Surroundings::below(&StyleHostRef::Element(element.to_ref()), kind, &get(above))))
}

/// The key of a record: what is above its host, from 1, and where that is.
fn key(above: Option<Number>, address: usize) -> (u32, usize) {
    (above.map_or(0, |above| above.0 + 1), address)
}

fn known(above: Option<Number>, address: usize, kind: Kind) -> Option<Number> {
    TABLE.with(|table| {
        let number = *table.by_host.borrow().get(&key(above, address))?;
        (table.records.borrow()[number as usize].kind == kind).then_some(Number(number))
    })
}

#[inline(never)]
fn add(above: Option<Number>, address: usize, record: Surroundings) -> Number {
    TABLE.with(|table| {
        let mut records = table.records.borrow_mut();
        let number = records.len() as u32;
        records.push(Rc::new(record));
        table.by_host.borrow_mut().insert(key(above, address), number);
        Number(number)
    })
}

impl Surroundings {
    fn below(host: &StyleHostRef, kind: Kind, above: &Self) -> Self {
        let weak = WeakHost::of(host);
        let (mut hosts, mut lists, mut has_silent) = (above.hosts.clone(), above.lists.clone(), above.has_silent);
        if kind.has_styles {
            let styles = host.styles();
            // The number says to the lists that their changes concern a record, also where there are no rules yet.
            let number = styles.number_with_lists();
            if styles.has_any_rules() {
                hosts.push(weak.clone());
                lists.push(number);
                has_silent |= !styles.speaks_to_all();
            }
        }
        Self {
            root: if kind.is_root { host.as_element().map(Ref::downgrade) } else { above.root.clone() },
            hosts,
            lists,
            has_silent,
            themes: RefCell::default(),
            host: Some(weak),
            kind,
        }
    }

    /// The root of the logical tree an element comes into.
    pub fn root(&self) -> Option<Ref<StyledElement>> {
        self.root.as_ref()?.upgrade()
    }

    /// The hosts whose styles have rules, the outermost first.
    pub fn hosts(&self) -> SmallVec<[StyleHostRef; 4]> {
        self.hosts.iter().filter_map(WeakHost::upgrade).collect()
    }

    pub fn has_hosts(&self) -> bool {
        !self.hosts.is_empty()
    }

    /// The numbers of the lists of the hosts (`engine::list_number`).
    #[cfg(test)]
    pub fn lists(&self) -> &[u32] {
        &self.lists
    }

    /// The numbers of the lists of the hosts (`engine::list_number`) that have something for elements with this style key: the styling of an element asks
    /// for no others, so that a list each instance of a template has for one of its parts does not set all other parts apart.
    pub fn lists_for(&self, key: &'static TypeInfo) -> SmallVec<[u32; 5]> {
        if !self.has_silent {
            return self.lists.clone();
        }
        let speaks = |host: &WeakHost| host.upgrade().is_none_or(|host| host.styles().speaks_to(key));
        self.hosts.iter().zip(&self.lists).filter(|(host, _)| speaks(host)).map(|(_, list)| *list).collect()
    }

    /// The control theme that is a resource for the style key of an element without resources of its own. `find` looks for it, for the first one.
    pub fn theme(&self, style_key: usize, find: impl FnOnce() -> Option<Ref<ControlTheme>>) -> Option<Ref<ControlTheme>> {
        let Some(now) = resource_answers_version() else { return find() };
        let known = {
            let themes = self.themes.borrow();
            (themes.version == now).then(|| themes.found.get(&style_key).map(|theme| theme.as_ref().map(WeakRef::upgrade))).flatten()
        };
        match known {
            Some(None) => return None,
            Some(Some(Some(theme))) => return Some(theme),
            _ => {}
        }
        let found = find();
        // A resource that is made for each question is not the answer of the next one.
        if resource_answers_version() == Some(now) {
            let mut themes = self.themes.borrow_mut();
            if themes.version != now {
                themes.version = now;
                themes.found.clear();
            }
            themes.found.insert(style_key, found.as_ref().map(Ref::downgrade));
        }
        found
    }
}

/// How many records there are, for the tests.
#[cfg(test)]
pub(crate) fn count() -> usize {
    TABLE.with(|table| table.records.borrow().len())
}

#[cfg(test)]
#[path = "surroundings_tests.rs"]
mod tests;
