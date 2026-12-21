//! Rules that ask for classes above the element: `.dark TextBlock`, `Border.card > TextBlock`.
//!
//! The original makes an activator for each element and each element above it that could have the classes, each
//! listening to those classes, and one more that joins them. Here an element has one activator for such a rule, and each
//! element above listens to its classes once for all the activators below it: when they change, it tells them in the
//! order they began to listen, the order the activators of the original are told in.

use crate::controls::IClassesChangedListener;
use crate::styling::activators::{IStyleActivator, StyleActivator, StyleActivatorBase, StyleClassActivator};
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
    above: SmallVec<[(Selector, Rc<[String]>); 2]>,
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
            if !part(node)?.classes().is_empty() {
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
        let mut above: SmallVec<[(Selector, Rc<[String]>); 2]> = SmallVec::new();
        let mut node = combinator.0.move_previous_or_parent()?;
        loop {
            above.push((node.clone(), part(node)?.classes()));
            match node.0.move_previous() {
                Some(previous) => node = previous,
                None => break,
            }
        }
        if own.is_empty() || above.iter().all(|(_, classes)| classes.is_empty()) {
            return None;
        }
        Some(Rc::new(Self { own, above, is_child }))
    }

    /// Whether an element above can match, whatever its classes are.
    fn can_match(&self, element: &StyledElement) -> bool {
        self.above.iter().all(|(node, _)| part(node).is_some_and(|part| part.match_fixed(element).is_ok()))
    }

    /// Whether an element above matches with the classes it has.
    fn matches(&self, element: &StyledElement) -> bool {
        let classes = element.classes().snapshot();
        self.above.iter().all(|(_, wanted)| wanted.is_empty() || StyleClassActivator::are_classes_matching(&classes, wanted))
    }

    /// The activator of the rule at `element`; `None` where the selector never matches it.
    pub(crate) fn activator_for(self: &Rc<Self>, element: &StyledElement) -> Option<Rc<dyn IStyleActivator>> {
        if !self.own.iter().all(|node| part(node).is_some_and(|part| part.match_fixed(element).is_ok())) {
            return None;
        }
        let mut providers = SmallVec::new();
        let mut above = element.parent();
        while let Some(ancestor) = above {
            if self.can_match(&ancestor) {
                providers.push(ancestor.to_ref().downgrade());
            }
            if self.is_child {
                break;
            }
            above = ancestor.parent();
        }
        if providers.is_empty() {
            return None;
        }
        let test = self.clone();
        Some(Rc::new_cyclic(|this| AboveActivator { base: StyleActivatorBase::new(), this: this.clone(), test, providers }))
    }
}

/// The activator of a rule that asks for classes above the element: on where one of the elements above that can match
/// has them.
struct AboveActivator {
    base: StyleActivatorBase,
    this: Weak<AboveActivator>,
    test: Rc<AboveTest>,
    providers: SmallVec<[WeakRef<StyledElement>; 1]>,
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
                listen(&provider, self.this.clone());
            }
        }
    }

    fn deinitialize(&self) {
        for provider in &self.providers {
            if let Some(provider) = provider.upgrade() {
                stop(&provider, &self.this);
            }
        }
    }
}

/// The classes of an element above, listened to once for all the activators below it.
struct Listening {
    element: WeakRef<StyledElement>,
    token: Cell<Option<NonZeroU64>>,
    below: RefCell<Vec<Weak<AboveActivator>>>,
}

impl IClassesChangedListener for Listening {
    fn changed(&self) {
        let below: SmallVec<[Rc<AboveActivator>; 8]> = self.below.borrow().iter().filter_map(Weak::upgrade).collect();
        for activator in below {
            if activator.base.is_subscribed() {
                activator.reevaluate_is_active();
            }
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

fn listen(element: &StyledElement, activator: Weak<AboveActivator>) {
    let at = address(element);
    let listening = LISTENING.with(|all| {
        let mut all = all.borrow_mut();
        let known = all.get(&at).filter(|known| known.element.upgrade().is_some_and(|held| address(&held) == at)).cloned();
        known.unwrap_or_else(|| {
            let listening = Rc::new(Listening { element: element.to_ref().downgrade(), token: Cell::new(None), below: RefCell::new(Vec::new()) });
            all.insert(at, listening.clone());
            listening
        })
    });
    if listening.token.get().is_none() {
        let token = element.classes().add_changed_listener(listening.clone());
        listening.token.set(NonZeroU64::new(token));
    }
    listening.below.borrow_mut().push(activator);
}

fn stop(element: &StyledElement, activator: &Weak<AboveActivator>) {
    let at = address(element);
    let Some(listening) = LISTENING.with(|all| all.borrow().get(&at).cloned()) else { return };
    let is_empty = {
        let mut below = listening.below.borrow_mut();
        if let Some(index) = below.iter().position(|held| held.ptr_eq(activator)) {
            below.remove(index);
        }
        below.retain(|held| held.strong_count() > 0);
        below.is_empty()
    };
    if is_empty {
        if let Some(token) = listening.token.take() {
            element.classes().remove_listener(token.get());
        }
        LISTENING.with(|all| all.borrow_mut().remove(&at));
    }
}
