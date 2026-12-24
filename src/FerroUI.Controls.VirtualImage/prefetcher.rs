//! Low-priority background [`ImagePrefetcher`] for upcoming virtualized items.

use crate::pipeline::IImageLoaderService;
use crate::types::{ImageFetchRequest, ImageLoadPriority};
use ferroui_base::threading::Dispatcher;
use ferroui_system::task::AbortHandle;
use ferroui_system::threading::CancellationToken;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct ActivePrefetch {
    token: CancellationToken,
    abort: AbortHandle,
}

/// Schedules low-priority background prefetching for upcoming virtualized items.
///
/// Prefetched [`crate::ImageHandle`] values are dropped immediately on completion so items
/// warm the pipeline's strong LRU cache (if budget permits) without pinning active handles.
/// Dropping the prefetcher cancels all in-flight prefetch requests deterministically.
pub struct ImagePrefetcher {
    pipeline: Rc<dyn IImageLoaderService>,
    in_flight: Rc<RefCell<FxHashMap<String, ActivePrefetch>>>,
    disposed: Cell<bool>,
}

impl ImagePrefetcher {
    /// Creates a prefetcher backed by `pipeline`.
    pub fn new(pipeline: Rc<dyn IImageLoaderService>) -> Self {
        Self {
            pipeline,
            in_flight: Rc::new(RefCell::new(FxHashMap::default())),
            disposed: Cell::new(false),
        }
    }

    /// Number of currently in-flight prefetch operations.
    pub fn active_prefetch_count(&self) -> usize {
        self.in_flight.borrow().len()
    }

    /// Schedules a best-effort low-priority prefetch for `source` at `(decode_width, decode_height)`.
    /// Duplicate in-flight keys are coalesced automatically.
    pub fn prefetch(&self, source: impl Into<String>, decode_width: i32, decode_height: i32) {
        if self.disposed.get() {
            return;
        }
        let source = source.into();
        if source.trim().is_empty() {
            return;
        }
        let w = decode_width.max(0);
        let h = decode_height.max(0);
        let key = format!("{source}|{w}x{h}");
        if self.in_flight.borrow().contains_key(&key) {
            return;
        }

        let token = CancellationToken::new();
        let req = ImageFetchRequest::new(source)
            .with_decode_size(w, h)
            .with_priority(ImageLoadPriority::Low);

        let pipeline = self.pipeline.clone();
        let in_flight = self.in_flight.clone();
        let key_for_task = key.clone();
        let token_for_task = token.clone();
        let task = Dispatcher::ui_thread().spawn_local(async move {
            let result = pipeline.load(req, token_for_task).await;
            // Dropping handle immediately transfers the decoded image into the strong LRU cache
            // (subject to budget) without pinning an active handle.
            drop(result);
            in_flight.borrow_mut().remove(&key_for_task);
        });
        let abort = task.abort_handle();
        self.in_flight
            .borrow_mut()
            .insert(key, ActivePrefetch { token, abort });
    }

    /// Schedules best-effort low-priority prefetches for a sequence of sources.
    pub fn prefetch_range<I, S>(&self, sources: I, decode_width: i32, decode_height: i32)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        if self.disposed.get() {
            return;
        }
        for source in sources {
            self.prefetch(source, decode_width, decode_height);
        }
    }

    /// Cancels all in-flight prefetch requests.
    pub fn cancel_all(&self) {
        let drained: Vec<ActivePrefetch> = self.in_flight.borrow_mut().drain().map(|(_, v)| v).collect();
        for entry in drained {
            entry.token.cancel();
            entry.abort.abort();
        }
    }

    /// Permanently disposes this prefetcher and cancels all in-flight prefetches.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.cancel_all();
    }
}

impl Drop for ImagePrefetcher {
    fn drop(&mut self) {
        self.dispose();
    }
}
