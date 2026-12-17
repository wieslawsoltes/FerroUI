//! RAII resource lease ensuring deterministic disposal of cached and uncached payloads.

use super::types::WebResourcePayload;
use crate::platform::AssetStream;
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

struct LeaseTracker {
    released: Cell<bool>,
    on_acquire: Option<Rc<dyn Fn()>>,
    on_release: Option<Rc<dyn Fn()>>,
}

impl Drop for LeaseTracker {
    fn drop(&mut self) {
        if !self.released.replace(true) {
            if let Some(release) = &self.on_release {
                release();
            }
        }
    }
}

/// RAII lease over a loaded [`WebResourcePayload`].
///
/// While any `WebResourceLease` clone for a cached entry is alive, the cache tracks its active
/// lease count so eviction or [`crate::platform::MemoryTrimLevel::Critical`] trims detach the
/// entry from the cache map without corrupting live callers; the underlying `Arc<[u8]>` drops
/// deterministically as soon as the final lease drops.
///
/// For uncached payloads (`ferres:`, `data:`, `CacheMode::NoStore`, or oversized responses), the
/// payload is owned solely by the returned lease and drops immediately when the lease drops.
pub struct WebResourceLease {
    payload: WebResourcePayload,
    tracker: Option<LeaseTracker>,
}

impl WebResourceLease {
    /// Creates a standalone lease that directly owns `payload` with no cache tracking.
    pub fn standalone(payload: WebResourcePayload) -> Self {
        Self { payload, tracker: None }
    }

    /// Creates a cache-tracked lease invoking `on_acquire` on clone and `on_release` on drop.
    pub(crate) fn tracked(
        payload: WebResourcePayload,
        on_acquire: Rc<dyn Fn()>,
        on_release: Rc<dyn Fn()>,
    ) -> Self {
        on_acquire();
        Self {
            payload,
            tracker: Some(LeaseTracker {
                released: Cell::new(false),
                on_acquire: Some(on_acquire),
                on_release: Some(on_release),
            }),
        }
    }

    /// Borrows the underlying [`WebResourcePayload`].
    #[inline]
    pub fn payload(&self) -> &WebResourcePayload {
        &self.payload
    }

    /// Borrows the raw payload bytes.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        self.payload.as_bytes()
    }

    /// Returns a shared immutable `Arc<[u8]>` handle to the payload bytes.
    #[inline]
    pub fn bytes_arc(&self) -> Arc<[u8]> {
        self.payload.bytes_arc()
    }

    /// Returns the payload byte length.
    #[inline]
    pub fn len(&self) -> usize {
        self.payload.len()
    }

    /// Returns `true` if the payload is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.payload.is_empty()
    }

    /// Returns the resolved URI of the resource.
    #[inline]
    pub fn resolved_uri(&self) -> &str {
        self.payload.resolved_uri()
    }

    /// Returns the optional MIME media type.
    #[inline]
    pub fn content_type(&self) -> Option<&str> {
        self.payload.content_type()
    }

    /// Opens a zero-copy readable, seekable [`AssetStream`] over the payload bytes.
    #[inline]
    pub fn to_stream(&self) -> Box<dyn AssetStream> {
        self.payload.to_stream()
    }

    /// Explicitly releases the cache lease tracking early (same as dropping `self`).
    pub fn dispose(self) {
        drop(self);
    }
}

impl Clone for WebResourceLease {
    fn clone(&self) -> Self {
        let tracker = self.tracker.as_ref().map(|t| {
            if let Some(acquire) = &t.on_acquire {
                acquire();
            }
            LeaseTracker {
                released: Cell::new(false),
                on_acquire: t.on_acquire.clone(),
                on_release: t.on_release.clone(),
            }
        });
        Self { payload: self.payload.clone(), tracker }
    }
}

impl fmt::Debug for WebResourceLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebResourceLease")
            .field("resolved_uri", &self.payload.resolved_uri())
            .field("len", &self.payload.len())
            .field("content_type", &self.payload.content_type())
            .field("tracked", &self.tracker.is_some())
            .finish()
    }
}
