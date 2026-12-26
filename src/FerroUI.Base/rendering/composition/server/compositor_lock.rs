//! The compositor lock: what the server compositor and its objects are
//! confined to.
//!
//! Upstream the server compositor is not bound to a thread. The render
//! thread renders its frames, and the UI thread renders it too at the
//! synchronous points of a platform that asks for that (a resize, the first
//! show, the disposal of a target); `ServerCompositor.Render` takes
//! `lock (_lock)` and server objects check that they are only touched under
//! it. The graph of server objects here is made of `Rc` and cells, so the
//! rule is carried by a type: [`LockedServerCompositor`] holds the graph and
//! only hands it out inside the lock.

use super::ServerCompositor;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, ThreadId};

// Moves an owned, thread-confined value without touching its contents. Only the
// owning render thread destroys it. If that thread has already stopped, the
// ManuallyDrop deliberately retains it rather than running a destructor elsewhere.
struct DeferredDrop(ManuallyDrop<Box<dyn std::any::Any>>);
// SAFETY: this wrapper is opaque off the owner thread; the queue only moves it.
unsafe impl Send for DeferredDrop {}

/// A lock that the thread holding it may enter again (`lock` in C#).
#[derive(Default)]
pub struct CompositorLock {
    state: Mutex<LockState>,
    released: Condvar,
}

#[derive(Default)]
struct LockState {
    owner: Option<ThreadId>,
    depth: usize,
}

impl CompositorLock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enters the lock, waiting while another thread holds it.
    pub fn enter(&self) -> CompositorLockGuard<'_> {
        let current = thread::current().id();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while state.owner.is_some_and(|owner| owner != current) {
            state = self.released.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.owner = Some(current);
        state.depth += 1;
        CompositorLockGuard { lock: self }
    }

    /// Whether the calling thread holds the lock.
    pub fn is_held_by_current_thread(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).owner == Some(thread::current().id())
    }
}

/// Leaves the lock when dropped.
pub struct CompositorLockGuard<'a> {
    lock: &'a CompositorLock,
}

impl Drop for CompositorLockGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.lock.state.lock().unwrap_or_else(|e| e.into_inner());
        state.depth -= 1;
        if state.depth == 0 {
            state.owner = None;
            drop(state);
            self.lock.released.notify_one();
        }
    }
}

/// The server compositor behind its lock.
pub struct LockedServerCompositor {
    lock: CompositorLock,
    /// `None` once the compositor has released it. Only touched under
    /// `lock` (or by the one thread of the dispatcher-thread mode).
    server: std::cell::UnsafeCell<Option<Rc<ServerCompositor>>>,
    /// The thread the graph is confined to besides the lock, once it is
    /// known: see [`confine_to_current_thread`](Self::confine_to_current_thread).
    /// Never set where both threads render.
    confined_to: OnceLock<ThreadId>,
    deferred_drops: Mutex<Vec<DeferredDrop>>,
    release_wakeup: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

// SAFETY: the server compositor and every object reachable from it are only
// touched by the thread that holds `lock`: `with` is the only way in, and
// what it hands out cannot outlive the call. Nothing that crosses to or from
// the server side is an `Rc` into this graph: batches, resources and jobs
// are `Send` (asserted where they are defined), the readback is atomic, and
// a job that runs inside the graph is called under the lock. The same-thread
// accessor of the compositor exists for the mode in which no second thread
// enters.
//
// What leaves the graph for a caller on the thread of the compositor leaves
// it in a type that keeps the rule: a feature of the render interface is
// handed out as a `RenderInterfaceFeature`, a `LockBound` over the handle
// the map of features holds, which lends the feature inside the lock and
// never the handle.
//
// What the graph shares with the thread of the compositor is shared by
// contract or held where it cannot be cloned: the platform graphics and
// their ready state feature are `Arc`s of `Send + Sync` objects, the clock of
// the render-thread mode is an `Arc` of a `Send + Sync` function with one
// `Rc` over it per side, and the handle of the render interface, an `Rc`
// whose other handles the UI thread clones and drops freely, is a private
// field of the context manager, which lends it by reference and has it
// dropped by the UI thread (`release_platform_handles` before the render
// thread releases the graph, `release` on the UI thread otherwise).
//
// What the type cannot check, and stays on the caller:
//
// - a caller of `with` (`Compositor::with_server`) gets the server
//   compositor itself, and must not let a handle of the graph escape the
//   closure by cloning an `Rc` out of it;
// - an object of the graph that returns an `Rc` from one of its methods to
//   a caller that will keep it outside the lock (a feature that creates a
//   context for its caller) must return one that shares no count with the
//   graph;
// - the render interface is called by both threads (the UI thread creates
//   geometries and bitmaps with it while a frame creates the backend
//   context): its contract is not `Sync`, so an implementation has to be
//   safe for that by itself, and its handle must only be looked up
//   (`capture_platform_render_interface`) by the thread whose service
//   locator holds it.
unsafe impl Send for LockedServerCompositor {}
unsafe impl Sync for LockedServerCompositor {}

impl LockedServerCompositor {
    pub(crate) fn new(server: Rc<ServerCompositor>) -> Self {
        Self {
            lock: CompositorLock::new(),
            server: std::cell::UnsafeCell::new(Some(server)),
            confined_to: OnceLock::new(),
            deferred_drops: Mutex::new(Vec::new()),
            release_wakeup: Mutex::new(None),
        }
    }

    /// Confines what the graph renders with to the calling thread: the
    /// render thread of a compositor whose thread never renders
    /// (`UseUiThreadForSynchronousCommits` false with a background loop).
    /// Called by every frame of such a compositor; the first one decides.
    ///
    /// The lock still orders every access. What this adds is for the objects
    /// that belong to one thread whatever lock is held (a graphics context
    /// that only exists in the thread that created it): the graph is
    /// released by this thread. Lock-bound values dropped elsewhere are queued
    /// back to it; a graph abandoned after that thread stops is retained safely.
    ///
    /// # Panics
    ///
    /// When another thread has rendered this compositor before.
    pub(crate) fn confine_to_current_thread(&self) {
        let current = thread::current().id();
        assert!(
            *self.confined_to.get_or_init(|| current) == current,
            "a compositor that is confined to its render thread was rendered by another thread"
        );
    }

    /// Whether the graph is confined to a thread that is not the calling
    /// one.
    pub(crate) fn is_confined_to_another_thread(&self) -> bool {
        self.confined_to.get().is_some_and(|thread| *thread != thread::current().id())
    }

    /// Runs `f` with the server compositor, under the lock.
    ///
    /// # Panics
    ///
    /// When the compositor has released the server compositor.
    pub fn with<R>(&self, f: impl FnOnce(&Rc<ServerCompositor>) -> R) -> R {
        match self.try_with(f) {
            Some(result) => result,
            None => panic!("the server compositor has been released"),
        }
    }

    /// Runs `f` with the server compositor, under the lock; `None` once the
    /// compositor has released it.
    pub fn try_with<R>(&self, f: impl FnOnce(&Rc<ServerCompositor>) -> R) -> Option<R> {
        let _guard = self.lock.enter();
        self.drain_deferred_drops();
        // SAFETY: the cell is only read and written under the lock, which
        // this thread holds. The handle taken here keeps the server
        // compositor alive for the call if `f` releases it, and is dropped
        // before the guard, under the lock.
        let server = unsafe { (*self.server.get()).clone() }?;
        Some(f(&server))
    }

    /// Whether `server` is the server compositor behind this lock. Called by
    /// a thread that holds a reference to a server compositor, which it only
    /// has inside the lock (or as the one thread of the dispatcher-thread
    /// mode).
    pub(crate) fn is_server(&self, server: &ServerCompositor) -> bool {
        // SAFETY: see above; the cell is read by a thread that is inside the
        // lock or is the only one.
        unsafe { (*self.server.get()).as_ref() }.is_some_and(|own| std::ptr::eq(Rc::as_ptr(own), server))
    }

    /// Runs `f` under the lock, without the server compositor.
    pub(crate) fn under_lock<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.lock.enter();
        f()
    }

    pub(crate) fn set_release_wakeup(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *self.release_wakeup.lock().unwrap() = Some(wake);
    }

    fn drain_deferred_drops(&self) {
        if self.is_confined_to_another_thread() { return; }
        let pending = std::mem::take(&mut *self.deferred_drops.lock().unwrap());
        for mut value in pending {
            // SAFETY: on the owner thread, under the compositor lock or during
            // exclusive final destruction of this holder (no other Arc remains).
            unsafe { ManuallyDrop::drop(&mut value.0) };
        }
    }

    /// Releases the server compositor, under the lock, on the calling
    /// thread. The compositor does this when it is dropped: the graph holds
    /// a handle that it shares with the UI thread and whose count is not
    /// atomic (the render interface), so it is released there and not by
    /// whichever thread drops the last handle to this object.
    ///
    /// Where the graph is confined to the render thread it is the other way
    /// round: the compositor lets go of the shared handles on its thread and
    /// the render thread calls this, as its last job.
    pub(crate) fn release(&self) {
        let _guard = self.lock.enter();
        self.drain_deferred_drops();
        // SAFETY: as in `try_with`.
        let server = unsafe { (*self.server.get()).take() };
        drop(server);
    }

    /// The server compositor without the lock: for the mode in which the
    /// thread of the compositor is the only one that ever enters.
    pub(crate) fn same_thread(&self) -> &Rc<ServerCompositor> {
        // SAFETY: in the dispatcher-thread mode one thread reads the cell and
        // releases it (when the compositor is dropped, after which nothing
        // calls this).
        match unsafe { (*self.server.get()).as_ref() } {
            Some(server) => server,
            None => panic!("the server compositor has been released"),
        }
    }
}

impl Drop for LockedServerCompositor {
    fn drop(&mut self) {
        if !self.is_confined_to_another_thread() { self.drain_deferred_drops(); }
        // The last handle to a graph that is confined to the render thread
        // and was never released there (the render loop stopped ticking
        // before the compositor was dropped): it holds objects that may only
        // be dropped by that thread, so it is leaked, as a `ThreadBound`
        // does. Otherwise the field is dropped as before.
        if self.is_confined_to_another_thread() {
            if let Some(server) = self.server.get_mut().take() {
                std::mem::forget(server);
            }
        }
    }
}

/// A value confined to the compositor lock: an object of the server side
/// that is not part of the graph of the server compositor.
///
/// Upstream an object of the render interface (an imported GPU image, the
/// feature that imports it, the context it belongs to) is created at the
/// request of the UI thread, then used and disposed by jobs of the render
/// thread; the garbage collector shares it. Here such an object is an `Rc`,
/// so it is bound to the lock under which every job runs: the value is
/// reached with the server compositor in hand, which a thread only has while
/// it is inside the lock (or, in the mode without a second thread, while it
/// is the one thread of the compositor), and it is dropped inside the lock.
/// Unlike a `ThreadBound` it does not depend on the thread: both the render
/// thread and the thread of the compositor reach it, one at a time.
///
/// Where the graph is confined to the render thread
/// ([`LockedServerCompositor::confine_to_current_thread`]) the value is
/// still reached by both threads under the lock, for what upstream reads
/// from the UI thread, but only the render thread drops it: dropped by
/// another thread it is queued for destruction on the render thread. If that
/// thread has already stopped, the value is retained rather than destroyed on
/// a thread that cannot safely touch it.
pub struct LockBound<T: 'static> {
    value: ManuallyDrop<T>,
    server: Arc<LockedServerCompositor>,
}

// SAFETY: the value is only reached through `get`, which asks for the server
// compositor the value is bound to: a reference a thread has only inside
// `LockedServerCompositor::with` (a job, or `Compositor::with_server`), or
// from the same-thread accessor in the mode in which no second thread
// enters. The value is dropped inside the lock too. So no two threads are in
// the value at once, and every use is ordered by the lock.
//
// What the type cannot check is on the caller: every handle that shares
// state with the value without synchronisation (a clone of an `Rc` inside
// it, an `Rc` it was built from) must itself only be touched, cloned and
// dropped inside the lock, which in practice means it lives in a `LockBound`
// of the same compositor or in the graph of the server compositor. A caller
// must not keep such a clone outside, clone one out of `get`, or bind a
// value that still shares an `Rc` with an object of its own thread.
unsafe impl<T: 'static> Send for LockBound<T> {}
unsafe impl<T: 'static> Sync for LockBound<T> {}

impl<T: 'static> LockBound<T> {
    /// Binds `value` to the lock of `locked`. `server` is the proof that the
    /// caller is inside the lock, where the value has to be put together
    /// when it clones handles of the server side.
    ///
    /// # Panics
    ///
    /// When `server` is not the server compositor of `locked`.
    pub(crate) fn new(locked: &Arc<LockedServerCompositor>, server: &ServerCompositor, value: T) -> Self {
        let bound = Self { value: ManuallyDrop::new(value), server: locked.clone() };
        bound.verify(server);
        bound
    }

    fn verify(&self, server: &ServerCompositor) {
        assert!(
            self.server.is_server(server),
            "the value is bound to the lock of another compositor"
        );
    }

    /// The value, for a caller that is inside the compositor lock: `server`
    /// is what a job receives and what `with` hands out.
    ///
    /// # Panics
    ///
    /// When `server` is not the server compositor the value is bound to.
    pub fn get<'a>(&'a self, server: &'a ServerCompositor) -> &'a T {
        self.verify(server);
        &self.value
    }

    /// The value as [`get`](Self::get) gives it, or `None` when it is bound to the lock of another compositor.
    pub fn of<'a>(&'a self, server: &'a ServerCompositor) -> Option<&'a T> {
        self.server.is_server(server).then(|| &*self.value)
    }

    /// Runs `f` with the value, for a caller that is not inside the
    /// compositor lock: the calling thread enters it for the call. `None`
    /// once the compositor has released the server compositor.
    ///
    /// What `f` gets must not leave it: see the note on the caller above.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&ServerCompositor, &T) -> R) -> Option<R> {
        self.server.try_with(|server| f(server, &self.value))
    }
}

impl<T: 'static> Drop for LockBound<T> {
    fn drop(&mut self) {
        // An object of the render interface is dropped by the thread it
        // belongs to. Returning interop/features to the UI thread must not turn
        // their ordinary final drop into a permanent native-device reference.
        if self.server.is_confined_to_another_thread() {
            // SAFETY: move exactly once, with no destructor or Rc count change
            // on this thread. T is 'static and its owner thread drains the box.
            let value = unsafe { ManuallyDrop::take(&mut self.value) };
            self.server.deferred_drops.lock().unwrap().push(DeferredDrop(ManuallyDrop::new(Box::new(value))));
            let wake = self.server.release_wakeup.lock().unwrap().clone();
            if let Some(wake) = wake { wake(); }
            return;
        }
        // The last handle may be dropped by either thread, outside a job:
        // the value is released inside the lock.
        let server = self.server.clone();
        // SAFETY: the value is not used after this.
        server.under_lock(|| unsafe { ManuallyDrop::drop(&mut self.value) });
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream.
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn the_holder_enters_again_and_others_wait() {
        let lock = Arc::new(CompositorLock::new());
        let inside = Arc::new(AtomicUsize::new(0));

        let outer = lock.enter();
        let inner = lock.enter();
        assert!(lock.is_held_by_current_thread());

        let (thread_lock, thread_inside) = (lock.clone(), inside.clone());
        let other = thread::spawn(move || {
            assert!(!thread_lock.is_held_by_current_thread());
            let _guard = thread_lock.enter();
            thread_inside.fetch_add(1, Ordering::SeqCst);
        });

        thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(0, inside.load(Ordering::SeqCst));
        drop(inner);
        thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(0, inside.load(Ordering::SeqCst));
        drop(outer);
        other.join().unwrap();
        assert_eq!(1, inside.load(Ordering::SeqCst));
        assert!(!lock.is_held_by_current_thread());
    }
}
