//! Rules that ask for classes above the element: `.dark TextBlock`, `Border.card > TextBlock`.
//!
//! The original makes an activator for each element and each element above it that could have the classes, each
//! listening to those classes, and one more that joins them. Here an element has one activator for such a rule, and each
//! element above listens to its classes once for all the activators below it: when they change, it tells them in the
//! order they began to listen, the order the activators of the original are told in.

use crate::controls::{ClassChange, IClassesChangedListener};
use crate::styling::activators::{ClassMatch, IStyleActivator, StyleActivator, StyleActivatorBase};
use crate::styling::{ChildSelector, DescendantSelector, Selector, TypeNameAndClassSelector};
use crate::{StyledElement, WeakRef};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

/// A selector of two compounds: one of the element, with a type or a name and no class, and one above it, with classes.
pub(crate) struct AboveTest {
    own: SmallVec<[Selector; 1]>,
    /// The parts of the compound above, each with its classes.
    above: SmallVec<[(Selector, Option<Rc<ClassMatch>>); 2]>,
    is_child: bool,
}

fn part(selector: &Selector) -> Option<&TypeNameAndClassSelector> {
    selector.node::<TypeNameAndClassSelector>()
}

impl AboveTest {
    /// The test of a selector of that form, `None` for any other.
    pub(crate) fn of(selector: &Selector) -> Option<Rc<Self>> {
        let mut own = SmallVec::new();
        let mut node = selector;
        let combinator = loop {
            if node.is_combinator() {
                break node;
            }
            if part(node)?.class_match().is_some() {
                return None;
            }
            own.push(node.clone());
            node = node.0.move_previous()?;
        };
        let is_child = if combinator.node::<ChildSelector>().is_some() {
            true
        } else if combinator.node::<DescendantSelector>().is_some() {
            false
        } else {
            return None;
        };
        let mut above: SmallVec<[(Selector, Option<Rc<ClassMatch>>); 2]> = SmallVec::new();
        let mut node = combinator.0.move_previous_or_parent()?;
        loop {
            above.push((node.clone(), part(node)?.class_match()));
            match node.0.move_previous() {
                Some(previous) => node = previous,
                None => break,
            }
        }
        if own.is_empty() || above.iter().all(|(_, classes)| classes.is_none()) {
            return None;
        }
        Some(Rc::new(Self { own, above, is_child }))
    }

    /// Whether an element above can match, whatever its classes are.
    fn can_match(&self, element: &StyledElement) -> bool {
        self.above.iter().all(|(node, _)| part(node).is_some_and(|part| part.match_fixed(element).is_ok()))
    }

    /// Whether the test of an element above asks for the class `name`.
    fn names_class(&self, name: &str) -> bool {
        self.above.iter().filter_map(|(_, wanted)| wanted.as_ref()).any(|wanted| wanted.names_class(name))
    }

    /// Whether an element above matches with the classes it has.
    fn matches(&self, element: &StyledElement) -> bool {
        let classes = element.classes();
        self.above.iter().filter_map(|(_, wanted)| wanted.as_ref()).all(|wanted| wanted.is_matched_by(&classes))
    }

    /// Whether the selector can match `element` at all: its own part does, and an element above can.
    pub(crate) fn could_match(&self, element: &StyledElement) -> bool {
        self.own_matches(element) && self.providers_of(element, |_| ()) > 0
    }

    fn own_matches(&self, element: &StyledElement) -> bool {
        self.own.iter().all(|node| part(node).is_some_and(|part| part.match_fixed(element).is_ok()))
    }

    /// Visits the elements above `element` that can match, nearest first; their number.
    fn providers_of(&self, element: &StyledElement, mut visit: impl FnMut(&StyledElement)) -> usize {
        let mut count = 0;
        let mut above = element.parent();
        while let Some(ancestor) = above {
            if self.can_match(&ancestor) {
                visit(&ancestor);
                count += 1;
            }
            if self.is_child {
                break;
            }
            above = ancestor.parent();
        }
        count
    }

    /// The activator of the rule at `element`; `None` where the selector never matches it.
    pub(crate) fn activator_for(self: &Rc<Self>, element: &StyledElement) -> Option<Rc<dyn IStyleActivator>> {
        if !self.own_matches(element) {
            return None;
        }
        let count = self.providers_of(element, |_| ());
        if count == 0 {
            return None;
        }
        let mut providers = SmallVec::with_capacity(count);
        self.providers_of(element, |ancestor| providers.push(ancestor.to_ref().downgrade()));
        let test = self.clone();
        Some(Rc::new_cyclic(|this| AboveActivator {
            base: StyleActivatorBase::new(),
            this: this.clone(),
            test,
            slots: RefCell::new(SmallVec::with_capacity(providers.len())),
            providers,
        }))
    }
}

/// The activator of a rule that asks for classes above the element: on where one of the elements above that can match
/// has them.
struct AboveActivator {
    base: StyleActivatorBase,
    this: Weak<AboveActivator>,
    test: Rc<AboveTest>,
    providers: SmallVec<[WeakRef<StyledElement>; 1]>,
    /// Where the activator is in the list of each element above it listens to.
    slots: RefCell<SmallVec<[(Rc<Listening>, usize); 1]>>,
}

impl AboveActivator {
    /// The list of `listening` was made shorter: the activator is at `at` in it now.
    fn moved(&self, listening: &Rc<Listening>, at: usize) {
        if let Some(slot) = self.slots.borrow_mut().iter_mut().find(|(of, _)| Rc::ptr_eq(of, listening)) {
            slot.1 = at;
        }
    }
}

impl StyleActivator for AboveActivator {
    fn base(&self) -> &StyleActivatorBase {
        &self.base
    }

    fn evaluate_is_active(&self) -> bool {
        self.providers.iter().any(|provider| provider.upgrade().is_some_and(|provider| self.test.matches(&provider)))
    }

    fn initialize(&self) {
        for provider in &self.providers {
            if let Some(provider) = provider.upgrade() {
                let slot = listen(&provider, self.this.clone());
                self.slots.borrow_mut().push(slot);
            }
        }
    }

    fn deinitialize(&self) {
        let slots = std::mem::take(&mut *self.slots.borrow_mut());
        for (listening, at) in slots {
            listening.stop(at, &self.this);
        }
    }
}

/// The classes of an element above, listened to once for all the activators below it.
struct Listening {
    this: Weak<Listening>,
    at: usize,
    element: WeakRef<StyledElement>,
    token: Cell<Option<NonZeroU64>>,
    /// The activators in the order they began to listen; one that stopped leaves an empty place until the list is made
    /// shorter, so that stopping does not look for it.
    below: RefCell<Vec<Weak<AboveActivator>>>,
    empty: Cell<usize>,
    /// How often the classes changed: what a test said of them holds as long as this stays.
    changes: Cell<u32>,
}

impl Listening {
    /// The activator at `at` stops listening.
    fn stop(&self, at: usize, activator: &Weak<AboveActivator>) {
        let (count, empty) = {
            let mut below = self.below.borrow_mut();
            match below.get_mut(at) {
                Some(held) if held.ptr_eq(activator) => *held = Weak::new(),
                _ => return,
            }
            self.empty.set(self.empty.get() + 1);
            (below.len(), self.empty.get())
        };
        if empty == count {
            self.end();
        } else if empty >= 16 && empty * 2 > count {
            self.shorten();
        }
    }

    /// Takes the empty places out, keeping the order, and tells the activators where they are now.
    fn shorten(&self) {
        let Some(this) = self.this.upgrade() else { return };
        let live: Vec<Weak<AboveActivator>> = self.below.borrow().iter().filter(|held| held.strong_count() > 0).cloned().collect();
        for (at, held) in live.iter().enumerate() {
            if let Some(activator) = held.upgrade() {
                activator.moved(&this, at);
            }
        }
        *self.below.borrow_mut() = live;
        self.empty.set(0);
    }

    /// Nobody listens any more: the classes are not listened to.
    fn end(&self) {
        self.below.borrow_mut().clear();
        self.empty.set(0);
        if let Some(element) = self.element.upgrade() {
            if let Some(token) = self.token.take() {
                element.classes().remove_listener(token.get());
            }
        }
        let at = self.at;
        let _ = LISTENING.try_with(|all| {
            let mut all = all.borrow_mut();
            if all.get(&at).is_some_and(|known| std::ptr::eq(&**known, self)) {
                all.remove(&at);
            }
        });
    }
}

impl IClassesChangedListener for Listening {
    fn changed(&self, change: &ClassChange<'_>) {
        // An activator whose test does not ask for the class that changed keeps its answer.
        let asks = |activator: &Rc<AboveActivator>| change.name().is_none_or(|name| activator.test.names_class(name));
        let below: SmallVec<[Rc<AboveActivator>; 8]> = self.below.borrow().iter().filter_map(Weak::upgrade).filter(asks).collect();
        self.changes.set(self.changes.get().wrapping_add(1));
        // Most of those below ask the same test of this one element: it is made once, and again where somebody who was told changed the classes.
        let mut known: Option<(*const AboveTest, u32, bool)> = None;
        for activator in below {
            if !activator.base.is_subscribed() {
                continue;
            }
            if activator.providers.len() != 1 {
                activator.reevaluate_is_active();
                continue;
            }
            let (test, changes) = (Rc::as_ptr(&activator.test), self.changes.get());
            let value = match known {
                Some((of, at, value)) if of == test && at == changes => value,
                _ => activator.evaluate_is_active(),
            };
            known = Some((test, changes, value));
            debug_assert_eq!(value, activator.evaluate_is_active(), "the classes are what they were");
            activator.is_active_now(value);
        }
    }
}

crate::ferro_thread_local! {
    /// The elements above that are listened to, by their addresses.
    static LISTENING: RefCell<FxHashMap<usize, Rc<Listening>>> = RefCell::new(FxHashMap::default());
}

fn address(element: &StyledElement) -> usize {
    element as *const StyledElement as usize
}

/// Has the activator listen to the classes of `element`: where it is in the list.
fn listen(element: &StyledElement, activator: Weak<AboveActivator>) -> (Rc<Listening>, usize) {
    let at = address(element);
    let listening = LISTENING.with(|all| {
        let mut all = all.borrow_mut();
        let known = all.get(&at).filter(|known| known.element.upgrade().is_some_and(|held| address(&held) == at)).cloned();
        known.unwrap_or_else(|| {
            let listening = Rc::new_cyclic(|this| Listening {
                this: this.clone(),
                at,
                element: element.to_ref().downgrade(),
                token: Cell::new(None),
                below: RefCell::new(Vec::new()),
                empty: Cell::new(0),
                changes: Cell::new(0),
            });
            all.insert(at, listening.clone());
            listening
        })
    });
    if listening.token.get().is_none() {
        let token = element.classes().add_changed_listener(listening.clone());
        listening.token.set(NonZeroU64::new(token));
    }
    let place = {
        let mut below = listening.below.borrow_mut();
        below.push(activator);
        below.len() - 1
    };
    (listening, place)
}
