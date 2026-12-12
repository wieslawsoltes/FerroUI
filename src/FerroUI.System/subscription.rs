//! The guard of a subscription or resource (C3b of #423, docs/idiomatic-rust-disposal.md).

use crate::IDisposable;
use std::fmt;
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// A subscription or resource released when the guard is dropped.
///
/// The guard holds the [`IDisposable`] handle an API returned and disposes it
/// once: when it is dropped, or earlier with [`dispose`](Self::dispose). A
/// subscription meant to last as long as its source is kept with
/// [`detach`](Self::detach), which gives the handle back without disposing it
/// (dropping an `Rc<dyn IDisposable>` keeps the subscription alive).
#[must_use = "dropping the guard releases it; call `detach()` to keep it for the life of its source"]
pub struct Subscription(ManuallyDrop<Rc<dyn IDisposable>>);

impl Subscription {
    /// The guard of `handle`.
    pub fn new(handle: Rc<dyn IDisposable>) -> Self {
        Subscription(ManuallyDrop::new(handle))
    }

    /// Releases the subscription now, the same as dropping the guard.
    pub fn dispose(self) {
        drop(self);
    }

    /// Keeps the subscription for the life of its source and returns its
    /// handle, which can still dispose it.
    pub fn detach(self) -> Rc<dyn IDisposable> {
        // The guard is never dropped from here on, so its handle is moved out once and never
        // disposed; no unwrap of an `Option` (and its panic path) in every caller.
        let mut this = ManuallyDrop::new(self);
        // SAFETY: `this` is not dropped and not used again, so the handle is taken exactly once.
        unsafe { ManuallyDrop::take(&mut this.0) }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: the handle is taken once, here: `detach` keeps the guard from being dropped.
        let handle = unsafe { ManuallyDrop::take(&mut self.0) };
        handle.dispose();
    }
}

impl From<Rc<dyn IDisposable>> for Subscription {
    fn from(handle: Rc<dyn IDisposable>) -> Self {
        Subscription::new(handle)
    }
}

impl fmt::Debug for Subscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Subscription")
    }
}
