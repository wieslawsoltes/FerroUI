//! RAII image handles, decoded results, and generation-versioned request gates.

use ferroui_base::media::IImage;
use ferroui_base::reactive::Subscription;
use ferroui_base::PixelSize;
use ferroui_system::task::AbortHandle;
use ferroui_system::threading::CancellationToken;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Result produced by an [`crate::IImageFormatDecoder`].
pub struct DecodedImageResult {
    /// Decoded FerroUI image (`Bitmap`, `DrawingImage`, etc.).
    pub image: Rc<dyn IImage>,
    /// Intrinsic or rasterized pixel dimensions.
    pub pixel_size: PixelSize,
    /// Estimated memory cost in bytes (used for LRU cache byte budgeting).
    pub estimated_bytes: u64,
    /// Canonical format identifier (e.g. `"png"`, `"webp"`, `"jpeg"`, `"svg"`).
    pub format_id: String,
}

impl DecodedImageResult {
    /// Creates a new decoded result, normalizing empty format ids to `"unknown"`.
    pub fn new(
        image: Rc<dyn IImage>,
        pixel_size: PixelSize,
        estimated_bytes: u64,
        format_id: impl Into<String>,
    ) -> Self {
        let id = format_id.into();
        let format_id = if id.trim().is_empty() { "unknown".to_owned() } else { id };
        Self {
            image,
            pixel_size,
            estimated_bytes,
            format_id,
        }
    }
}

struct ImageHandleInner {
    image: RefCell<Option<Rc<dyn IImage>>>,
    pixel_size: PixelSize,
    estimated_bytes: u64,
    format_id: String,
    on_release: RefCell<Option<Box<dyn FnOnce()>>>,
    disposed: Cell<bool>,
}

impl ImageHandleInner {
    fn release(&self) {
        if self.disposed.replace(true) {
            return;
        }
        // Drop the image reference BEFORE invoking on_release so refcounts are already lowered.
        self.image.borrow_mut().take();
        if let Some(release) = self.on_release.borrow_mut().take() {
            release();
        }
    }
}

impl Drop for ImageHandleInner {
    fn drop(&mut self) {
        self.release();
    }
}

/// RAII lease to a cached or active decoded image.
///
/// While an [`ImageHandle`] is alive, its backing entry in [`crate::MemoryImageStore`] is kept
/// alive even if evicted from the strong LRU cache. Dropping (or calling [`Self::dispose`])
/// immediately releases the lease; when no active handles remain on an evicted, expired, or
/// oversized entry, the underlying [`IImage`] drops deterministically.
pub struct ImageHandle {
    inner: ImageHandleInner,
}

impl ImageHandle {
    /// Creates a standalone handle with no backing store lease.
    pub fn owned(result: DecodedImageResult) -> Self {
        Self::with_release(result, || {})
    }

    /// Creates a handle that runs `on_release` deterministically on [`Self::dispose`] or [`Drop`].
    pub fn with_release(result: DecodedImageResult, on_release: impl FnOnce() + 'static) -> Self {
        Self {
            inner: ImageHandleInner {
                image: RefCell::new(Some(result.image)),
                pixel_size: result.pixel_size,
                estimated_bytes: result.estimated_bytes,
                format_id: result.format_id,
                on_release: RefCell::new(Some(Box::new(on_release))),
                disposed: Cell::new(false),
            },
        }
    }

    /// Returns a cloned reference to the underlying image, or `None` if already disposed.
    pub fn image(&self) -> Option<Rc<dyn IImage>> {
        if self.inner.disposed.get() {
            return None;
        }
        self.inner.image.borrow().clone()
    }

    /// Returns the decoded pixel dimensions.
    pub fn pixel_size(&self) -> PixelSize {
        self.inner.pixel_size
    }

    /// Returns the estimated memory footprint in bytes.
    pub fn estimated_bytes(&self) -> u64 {
        self.inner.estimated_bytes
    }

    /// Returns the canonical format identifier.
    pub fn format_id(&self) -> &str {
        &self.inner.format_id
    }

    /// Returns `true` if [`Self::dispose`] has already been called.
    pub fn is_disposed(&self) -> bool {
        self.inner.disposed.get()
    }

    /// Deterministically releases this lease early (idempotent; also invoked automatically on `Drop`).
    pub fn dispose(&self) {
        self.inner.release();
    }
}

/// Versioned request token returned by [`RequestGenerationGate::begin_new`].
#[derive(Clone)]
pub struct RequestToken {
    generation: u64,
    cancellation_token: CancellationToken,
}

impl RequestToken {
    /// Monotonic generation identifier of this request.
    #[inline]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Cancellation token associated with this generation.
    #[inline]
    pub fn cancellation_token(&self) -> &CancellationToken {
        &self.cancellation_token
    }

    /// Returns `true` if this generation's token has been canceled.
    #[inline]
    pub fn is_canceled(&self) -> bool {
        self.cancellation_token.is_cancelled()
    }
}

struct GateState {
    generation: u64,
    active_token: Option<CancellationToken>,
    active_abort: Option<AbortHandle>,
    active_debounce: Option<Subscription>,
    active_handle: Option<ImageHandle>,
    disposed: bool,
}

/// Coordinates generation-versioned async image requests and owns the active [`ImageHandle`].
///
/// Guarantees that stale responses from rapid scrolling or recycled containers are always
/// rejected and deterministically disposed, and that dropping the gate immediately cancels
/// in-flight tasks/timers and drops the active handle.
pub struct RequestGenerationGate {
    state: RefCell<GateState>,
}

impl Default for RequestGenerationGate {
    fn default() -> Self {
        Self::new()
    }
}

impl RequestGenerationGate {
    /// Creates a fresh idle generation gate.
    pub fn new() -> Self {
        Self {
            state: RefCell::new(GateState {
                generation: 0,
                active_token: None,
                active_abort: None,
                active_debounce: None,
                active_handle: None,
                disposed: false,
            }),
        }
    }

    /// Current monotonic generation counter.
    pub fn generation(&self) -> u64 {
        self.state.borrow().generation
    }

    /// Returns `true` if an active [`ImageHandle`] is currently committed.
    pub fn has_active_handle(&self) -> bool {
        self.state.borrow().active_handle.is_some()
    }

    /// Begins a new request generation, canceling any prior in-flight work/debounce and
    /// releasing any prior active [`ImageHandle`].
    pub fn begin_new(&self) -> Option<RequestToken> {
        let (old_token, old_abort, old_debounce, old_handle, next_token) = {
            let mut st = self.state.borrow_mut();
            if st.disposed {
                return None;
            }
            let old_token = st.active_token.take();
            let old_abort = st.active_abort.take();
            let old_debounce = st.active_debounce.take();
            let old_handle = st.active_handle.take();
            st.generation = st.generation.wrapping_add(1).max(1);
            let ct = CancellationToken::new();
            st.active_token = Some(ct.clone());
            (
                old_token,
                old_abort,
                old_debounce,
                old_handle,
                RequestToken {
                    generation: st.generation,
                    cancellation_token: ct,
                },
            )
        };
        Self::cleanup(old_token, old_abort, old_debounce, old_handle);
        Some(next_token)
    }

    /// Associates a spawned task [`AbortHandle`] with `token` if `token` is still current.
    /// Otherwise aborts `abort` immediately.
    pub fn set_abort_handle(&self, token: &RequestToken, abort: AbortHandle) {
        let mut st = self.state.borrow_mut();
        if !st.disposed && Self::is_current_locked(&st, token) {
            if let Some(prev) = st.active_abort.replace(abort) {
                prev.abort();
            }
        } else {
            drop(st);
            abort.abort();
        }
    }

    /// Associates a debounce timer [`Subscription`] with `token` if `token` is still current.
    pub fn set_debounce(&self, token: &RequestToken, sub: Subscription) {
        let mut st = self.state.borrow_mut();
        if !st.disposed && Self::is_current_locked(&st, token) {
            st.active_debounce = Some(sub);
        } else {
            drop(st);
            drop(sub);
        }
    }

    /// Returns `true` if `token` is still the active, uncanceled generation.
    pub fn is_current(&self, token: &RequestToken) -> bool {
        let st = self.state.borrow();
        !st.disposed && Self::is_current_locked(&st, token)
    }

    /// Commits `handle` if and only if `token` is still the active uncanceled generation.
    /// If rejected (stale/canceled/disposed), `handle` is dropped immediately.
    pub fn try_commit_handle(&self, token: &RequestToken, handle: Option<ImageHandle>) -> bool {
        let (accepted, to_drop) = {
            let mut st = self.state.borrow_mut();
            if !st.disposed && Self::is_current_locked(&st, token) {
                let prev = st.active_handle.take();
                st.active_handle = handle;
                (true, prev)
            } else {
                (false, handle)
            }
        };
        drop(to_drop);
        accepted
    }

    /// Marks `token` finished, clearing its active cancellation token/abort/debounce without
    /// releasing any committed handle.
    pub fn try_complete(&self, token: &RequestToken) -> bool {
        let (ok, old_debounce) = {
            let mut st = self.state.borrow_mut();
            if !st.disposed && Self::is_current_locked(&st, token) {
                st.active_token = None;
                st.active_abort = None;
                (true, st.active_debounce.take())
            } else {
                (false, None)
            }
        };
        drop(old_debounce);
        ok
    }

    /// Cancels any active request and releases any committed handle, keeping the gate reusable.
    pub fn cancel_and_release(&self) {
        let (old_token, old_abort, old_debounce, old_handle) = {
            let mut st = self.state.borrow_mut();
            if st.disposed {
                return;
            }
            st.generation = st.generation.wrapping_add(1).max(1);
            (
                st.active_token.take(),
                st.active_abort.take(),
                st.active_debounce.take(),
                st.active_handle.take(),
            )
        };
        Self::cleanup(old_token, old_abort, old_debounce, old_handle);
    }

    /// Permanently disposes the gate, canceling all work and dropping any committed handle.
    pub fn dispose(&self) {
        let (old_token, old_abort, old_debounce, old_handle) = {
            let mut st = self.state.borrow_mut();
            if st.disposed {
                return;
            }
            st.disposed = true;
            st.generation = st.generation.wrapping_add(1).max(1);
            (
                st.active_token.take(),
                st.active_abort.take(),
                st.active_debounce.take(),
                st.active_handle.take(),
            )
        };
        Self::cleanup(old_token, old_abort, old_debounce, old_handle);
    }

    #[inline]
    fn is_current_locked(st: &GateState, token: &RequestToken) -> bool {
        st.active_token.is_some()
            && token.generation == st.generation
            && !token.cancellation_token.is_cancelled()
    }

    fn cleanup(
        old_token: Option<CancellationToken>,
        old_abort: Option<AbortHandle>,
        old_debounce: Option<Subscription>,
        old_handle: Option<ImageHandle>,
    ) {
        drop(old_debounce);
        if let Some(token) = old_token {
            token.cancel();
        }
        if let Some(abort) = old_abort {
            abort.abort();
        }
        if let Some(handle) = old_handle {
            handle.dispose();
        }
    }
}

impl Drop for RequestGenerationGate {
    fn drop(&mut self) {
        self.dispose();
    }
}
