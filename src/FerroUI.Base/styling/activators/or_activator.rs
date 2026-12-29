use super::{IStyleActivator, IStyleActivatorSink, StyleActivator, StyleActivatorBase};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// An aggregate activator which is active when any of its inputs are active.
pub(crate) struct OrActivator {
    base: StyleActivatorBase,
    this: Weak<OrActivator>,
    sources: RefCell<Vec<Rc<dyn IStyleActivator>>>,
}

impl OrActivator {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            base: StyleActivatorBase::new(),
            this: this.clone(),
            sources: RefCell::new(Vec::new()),
        })
    }

    pub fn count(&self) -> usize {
        self.sources.borrow().len()
    }

    pub fn add(&self, activator: Rc<dyn IStyleActivator>) {
        self.sources.borrow_mut().push(activator);
    }

    fn sink(&self) -> Weak<dyn IStyleActivatorSink> {
        self.this.clone()
    }
}

impl IStyleActivatorSink for OrActivator {
    fn on_next(&self, _value: bool) {
        self.reevaluate_is_active();
    }
}

impl StyleActivator for OrActivator {
    fn base(&self) -> &StyleActivatorBase {
        &self.base
    }

    fn evaluate_is_active(&self) -> bool {
        let sources = self.sources.borrow();
        if sources.is_empty() {
            return true;
        }
        sources.iter().any(|source| source.get_is_active())
    }

    fn look_at_sources(&self) -> Option<bool> {
        // Every source is looked at; the value is that of `evaluate_is_active`, true for none.
        let sources = self.sources.borrow();
        let mut result = sources.is_empty();
        for source in sources.iter() {
            if source.look() {
                result = true;
            }
        }
        Some(result)
    }

    fn hears_every_change(&self) -> bool {
        self.sources.borrow().iter().all(|source| source.kept().is_some())
    }

    fn initialize(&self) {
        for source in self.sources.borrow().iter() {
            source.subscribe(self.sink());
        }
    }

    fn deinitialize(&self) {
        let sink = self.sink();
        for source in self.sources.borrow().iter() {
            source.unsubscribe(&sink);
        }
    }
}
