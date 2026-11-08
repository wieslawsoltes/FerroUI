use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::IDisposable;

/// Factory for common [`IDisposable`] implementations.
pub struct Disposable;

struct EmptyDisposable;

impl IDisposable for EmptyDisposable {
    fn dispose(&self) {}
}

/// The disposable of [`Disposable::create`]: one type for every action, so that its `dispose`,
/// its table of `IDisposable` and the release of its `Rc` exist once in the executable rather than
/// once per closure (#569). The action is boxed; only the box is typed by the closure.
struct AnonymousDisposable {
    action: Cell<Option<Box<dyn FnOnce()>>>,
}

impl IDisposable for AnonymousDisposable {
    fn dispose(&self) {
        if let Some(action) = self.action.take() {
            action();
        }
    }
}

impl Disposable {
    /// A disposable that does nothing.
    pub fn empty() -> Rc<dyn IDisposable> {
        crate::ferro_thread_local! {
            static EMPTY: Rc<dyn IDisposable> = Rc::new(EmptyDisposable);
        }
        EMPTY.with(Rc::clone)
    }

    /// A disposable that runs `action` the first time it is disposed.
    #[inline]
    pub fn create(action: impl FnOnce() + 'static) -> Rc<dyn IDisposable> {
        Self::create_boxed(Box::new(action))
    }

    /// [`create`](Self::create) for an action that is boxed already: what the typed forms call.
    fn create_boxed(action: Box<dyn FnOnce()>) -> Rc<dyn IDisposable> {
        Rc::new(AnonymousDisposable { action: Cell::new(Some(action)) })
    }

    /// A disposable that gives `state` to `dispose` the first time it is
    /// disposed.
    pub fn create_with_state<TState: 'static>(
        state: TState,
        dispose: impl FnOnce(TState) + 'static,
    ) -> Rc<dyn IDisposable> {
        Self::create_boxed(Box::new(move || dispose(state)))
    }
}

/// Holds a replaceable inner disposable; assigning a new one disposes the
/// previous one.
#[derive(Default)]
pub struct SerialDisposable {
    current: RefCell<Option<Rc<dyn IDisposable>>>,
    disposed: Cell<bool>,
}

impl SerialDisposable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, value: Option<Rc<dyn IDisposable>>) {
        if self.disposed.get() {
            if let Some(v) = value {
                v.dispose();
            }
            return;
        }
        let old = self.current.replace(value);
        if let Some(old) = old {
            old.dispose();
        }
    }
}

impl IDisposable for SerialDisposable {
    fn dispose(&self) {
        if !self.disposed.replace(true) {
            if let Some(old) = self.current.take() {
                old.dispose();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream: the original has no tests of this type.
    use super::*;

    #[test]
    fn a_disposable_with_state_gives_it_to_the_action_once() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let target = Disposable::create_with_state(5, move |state: i32| s.borrow_mut().push(state));

        assert!(seen.borrow().is_empty());
        target.dispose();
        target.dispose();
        assert_eq!(vec![5], *seen.borrow());
    }

    // #569: one adapter type for every action.
    #[test]
    fn a_created_disposable_runs_its_action_once() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let target = Disposable::create(move || c.set(c.get() + 1));

        assert_eq!(0, count.get());
        target.dispose();
        target.dispose();
        assert_eq!(1, count.get());
    }

    #[test]
    fn disposing_from_the_action_does_not_run_it_again() {
        let count = Rc::new(Cell::new(0));
        let slot: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::new(RefCell::new(None));
        let (c, s) = (count.clone(), slot.clone());
        let target = Disposable::create(move || {
            c.set(c.get() + 1);
            let again = s.borrow().clone();
            if let Some(again) = again {
                again.dispose();
            }
        });
        *slot.borrow_mut() = Some(target.clone());

        target.dispose();
        assert_eq!(1, count.get());
        slot.borrow_mut().take();
    }

    #[test]
    fn a_disposable_dropped_undisposed_drops_its_action_without_running_it() {
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        let target = Disposable::create(move || c.set(c.get() + 1));

        assert_eq!(2, Rc::strong_count(&count));
        drop(target);
        assert_eq!(1, Rc::strong_count(&count));
        assert_eq!(0, count.get());
    }
}
