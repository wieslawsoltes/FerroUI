//! Where elements look for resources, and the sets they have there.
//!
//! What a setter of a resource gives an element is decided by the hosts of resources at the element and above it, by its
//! theme variant and by its class. Elements that have all of these in common find the same, so it is looked up once: the
//! hosts and the theme variant are a [`Scope`], and in a scope a set with setters of resources has a form in which these
//! are plain values as those of any other setter ([`StyleSet::in_scope_of`](super::StyleSet::in_scope_of)).
//!
//! A scope keeps for each set the form it has there. The form holds as long as no resource changes
//! ([`shared_lookups::changes`]); after a change the values are looked up again, and the elements keep the form where they
//! are the same. A scope ends when one of its hosts leaves its tree, and lets go of the sets with every change of a list of
//! styles.

use super::set::StyleSet;
use crate::controls::{resource_preview, shared_lookups};
use crate::styling::{IStyleHost, StyleHostRef, ThemeVariant};
use crate::{FerroObject, StyledElement};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The hosts from the nearest to the outermost, by their addresses.
type Hosts = SmallVec<[usize; 4]>;

/// The scopes that are kept: of more, all are made anew.
const MOST: usize = 128;

/// What the elements with the same hosts of resources and the same theme variant have in common.
pub(crate) struct Scope {
    /// Its number: no other scope has it.
    number: u64,
    /// The hosts that are no elements, held so that no other one gets their addresses. An element says when it ends.
    _others: SmallVec<[Weak<dyn IStyleHost>; 1]>,
    /// The form of each set, by its address.
    sets: RefCell<FxHashMap<usize, Form>>,
}

/// The form that a set has in a scope.
struct Form {
    /// The set itself, held for its address.
    _of: Rc<StyleSet>,
    /// The number of changes of resources, and of values the form had, when the elements of the scope were last seen to find
    /// the values of the form.
    seen: (u64, u32),
    /// `None` where each element finds its own values.
    form: Option<Rc<StyleSet>>,
}

#[derive(Default)]
struct Scopes {
    /// The scope that was asked for last, which the parts of a control ask for one after the other.
    last: Option<(Hosts, Option<ThemeVariant>, Rc<Scope>)>,
    all: FxHashMap<Hosts, SmallVec<[(Option<ThemeVariant>, Rc<Scope>); 1]>>,
    count: usize,
    /// The number of the scope that was made last.
    number: u64,
    /// A bit for the address of each host of a scope: most elements that begin or end are in none.
    hosts: u64,
}

crate::ferro_thread_local! {
    static SCOPES: RefCell<Scopes> = RefCell::new(Scopes::default());
}

fn bit(host: usize) -> u64 {
    1 << ((host >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as usize) >> (usize::BITS - 6))
}

/// The scope of the resources of an element. `None` while candidates of a reload are looked at, and for an element that is
/// in no tree and has hosts all the same: nobody would say when these leave.
fn scope_of(element: &StyledElement) -> Option<Rc<Scope>> {
    if resource_preview::is_active() {
        return None;
    }
    let mut hosts = Hosts::new();
    let mut others: SmallVec<[Weak<dyn IStyleHost>; 1]> = SmallVec::new();
    if element.answers_lookups() {
        hosts.push(element.address());
    }
    let mut above = element.styling_parent();
    while let Some(host) = above {
        match &host {
            StyleHostRef::Element(element) if !element.answers_lookups() => {}
            StyleHostRef::Element(element) => hosts.push(element.address()),
            StyleHostRef::Other(other) => {
                hosts.push(Rc::as_ptr(other) as *const () as usize);
                others.push(Rc::downgrade(other));
            }
        }
        above = host.styling_parent();
    }
    if !hosts.is_empty() && !element.is_attached_to_logical_tree() {
        return None;
    }
    let theme = element.actual_theme_variant();
    let mut gone = None;
    let scope = SCOPES.with(|scopes| {
        let mut scopes = scopes.borrow_mut();
        if let Some((known, variant, scope)) = &scopes.last {
            if *known == hosts && *variant == theme {
                return scope.clone();
            }
        }
        let known = scopes.all.get(&hosts).and_then(|all| all.iter().find(|(variant, _)| *variant == theme));
        let scope = match known.map(|(_, scope)| scope.clone()) {
            Some(scope) => scope,
            None => {
                let number = scopes.number + 1;
                if scopes.count >= MOST {
                    gone = Some(std::mem::take(&mut *scopes));
                }
                scopes.number = number;
                let scope = Rc::new(Scope { number, _others: others, sets: RefCell::default() });
                scopes.count += 1;
                scopes.hosts |= hosts.iter().fold(0, |bits, host| bits | bit(*host));
                scopes.all.entry(hosts.clone()).or_default().push((theme.clone(), scope.clone()));
                scope
            }
        };
        scopes.last = Some((hosts, theme, scope.clone()));
        scope
    });
    // Outside the borrow, as all that is let go of here: a value may have anything in it.
    drop(gone);
    Some(scope)
}

/// The form of `set` for an element where it is: with the values of its resources, or the set itself, where it looks up no
/// resource or where the element finds what is not for others.
pub(crate) fn in_scope(set: &Rc<StyleSet>, owner: &FerroObject) -> Rc<StyleSet> {
    let set = set.of_every_scope();
    if !set.looks_up() || !is_shared() {
        return set.clone();
    }
    let Some(element) = owner.downcast_ref::<StyledElement>() else { return set.clone() };
    let Some(scope) = scope_of(element) else { return set.clone() };
    let changes = shared_lookups::changes();
    let place = Rc::as_ptr(set) as usize;
    let mut before = None;
    if let Some(known) = scope.sets.borrow().get(&place) {
        if known.seen == (changes, known.form.as_ref().map_or(0, |form| form.known_values())) {
            known.form.iter().for_each(|form| form.is_right_in(scope.number, changes));
            return known.form.as_ref().unwrap_or(set).clone();
        }
        before = known.form.clone();
    }
    let form = set.in_scope_of(element, before);
    let seen = (changes, form.as_ref().map_or(0, |form| form.known_values()));
    form.iter().for_each(|form| form.is_right_in(scope.number, changes));
    let old = scope.sets.borrow_mut().insert(place, Form { _of: set.clone(), seen, form: form.clone() });
    drop(old);
    form.unwrap_or_else(|| set.clone())
}

/// Whether a form is known to have what all its elements find, so that none has to look where it is: only one scope has it,
/// and has seen it since resources last changed.
pub(crate) fn is_right_now(set: &StyleSet) -> bool {
    set.is_right_at(shared_lookups::changes())
}

crate::ferro_thread_local! {
    /// The element that last found its resources, with what [`now`] said then.
    static LAST_FOUND: Cell<[u64; 4]> = const { Cell::new([0; 4]) };
}

fn now(owner: &FerroObject, set: &StyleSet) -> [u64; 4] {
    let address = |of: *const ()| of as usize as u64;
    [address(std::ptr::from_ref(owner).cast()), address(std::ptr::from_ref(set).cast()), shared_lookups::changes(), u64::from(set.known_values())]
}

/// An element that is styled in a tree is told of the resources there right after: it has found them.
pub(crate) fn has_found(owner: &FerroObject, set: &StyleSet) {
    if set.is_form() {
        LAST_FOUND.set(now(owner, set));
    }
}

/// Whether the element is the last that found its resources, and nothing changed since.
pub(crate) fn has_just_found(owner: &FerroObject, set: &StyleSet) -> bool {
    LAST_FOUND.get() == now(owner, set)
}

/// The scopes let go of the sets: a list of styles changed, whose rules some may have.
pub(super) fn forget_sets() {
    let scopes: SmallVec<[Rc<Scope>; 8]> = SCOPES
        .try_with(|scopes| {
            let Ok(scopes) = scopes.try_borrow() else { return SmallVec::new() };
            scopes.all.values().flatten().map(|(_, scope)| scope.clone()).collect()
        })
        .unwrap_or_default();
    for scope in scopes {
        let sets = scope.sets.try_borrow_mut().map(|mut sets| std::mem::take(&mut *sets));
        drop(sets);
    }
}

/// A host leaves its tree or ends: its scopes end. A resource may hold the tree it was declared in, so nothing but the
/// elements holds the values from here on, and the next host at this address is another one.
pub(crate) fn host_leaves(host: usize) {
    shared_lookups::ends(host);
    let gone = SCOPES.try_with(|scopes| {
        let mut gone: SmallVec<[Rc<Scope>; 2]> = SmallVec::new();
        let Ok(mut scopes) = scopes.try_borrow_mut() else { return gone };
        if scopes.hosts & bit(host) == 0 {
            return gone;
        }
        if scopes.last.as_ref().is_some_and(|(hosts, _, _)| hosts.contains(&host)) {
            gone.extend(scopes.last.take().map(|(_, _, scope)| scope));
        }
        scopes.all.retain(|hosts, all| {
            let stays = !hosts.contains(&host);
            if !stays {
                gone.extend(all.drain(..).map(|(_, scope)| scope));
            }
            stays
        });
        scopes.count = scopes.all.values().map(|all| all.len()).sum();
        gone
    });
    drop(gone);
}

/// What an element that had resources or styles of its own says when it ends.
#[derive(Default)]
pub(crate) struct HostOfScopes(Cell<usize>);

impl HostOfScopes {
    /// The element begins to have some.
    pub fn begins(&self, element: &StyledElement) {
        self.0.set(element.address());
    }
}

impl Drop for HostOfScopes {
    fn drop(&mut self) {
        if self.0.get() != 0 {
            host_leaves(self.0.get());
        }
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    static SHARED: Cell<bool> = const { Cell::new(true) };
}

/// Whether the values of resources are shared. The tests compare with elements that look each up themselves.
#[cfg(test)]
fn is_shared() -> bool {
    SHARED.with(Cell::get)
}

#[cfg(not(test))]
#[inline(always)]
const fn is_shared() -> bool {
    true
}

#[cfg(test)]
pub(crate) fn share(value: bool) {
    SHARED.with(|shared| shared.set(value));
}
