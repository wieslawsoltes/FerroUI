use super::{IStyleActivator, IStyleActivatorSink, StyleActivator, StyleActivatorBase};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// An aggregate activator which is active when all of its inputs are active.
pub(crate) struct AndActivator {
    base: StyleActivatorBase,
    this: Weak<AndActivator>,
    sources: RefCell<Vec<Rc<dyn IStyleActivator>>>,
}

impl AndActivator {
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            base: StyleActivatorBase::new(),
            this: this.clone(),
            sources: RefCell::new(Vec::new()),
        })
    }

    #[allow(dead_code)]
    pub fn count(&self) -> usize {
        self.sources.borrow().len()
    }

    pub fn add(&self, activator: Rc<dyn IStyleActivator>) {
        if self.base.is_subscribed() {
            panic!("AndActivator is already subscribed.");
        }
        self.sources.borrow_mut().push(activator);
    }

    fn sink(&self) -> Weak<dyn IStyleActivatorSink> {
        self.this.clone()
    }
}

impl IStyleActivatorSink for AndActivator {
    fn on_next(&self, _value: bool) {
        self.reevaluate_is_active();
    }
}

impl StyleActivator for AndActivator {
    fn base(&self) -> &StyleActivatorBase {
        &self.base
    }

    fn evaluate_is_active(&self) -> bool {
        // Every source is evaluated, as each evaluation also records the
        // initial value of that source.
        let sources = self.sources.borrow();
        let mut result = true;
        for source in sources.iter() {
            if !source.get_is_active() {
                result = false;
            }
        }
        result
    }

    fn look_at_sources(&self) -> Option<bool> {
        // Every source is looked at, as `evaluate_is_active` evaluates every one.
        let sources = self.sources.borrow();
        let mut result = true;
        for source in sources.iter() {
            if !source.look() {
                result = false;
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
