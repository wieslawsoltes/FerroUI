//! 8-byte opaque owner slot for [`CompositionDrawItem`](crate::CompositionDrawItem)
//! and [`CompositionDrawListVisual`](crate::CompositionDrawListVisual).
//!
//! Encoding (`u64`, `!Send + !Sync`):
//! - `0`: empty (no owner; zero drop cost)
//! - odd (`(tag << 1) | 1`): standalone 63-bit client tag (zero drop cost)
//! - even non-zero: opaque weak owner handle managed via registered hooks
//!   (used by `ferroui-base` to reference a UI-tree `Visual` without adding
//!   a dependency on `ferroui-base` or expanding `CompositionDrawItem` beyond
//!   its 80-byte allocator bucket).

use ferroui_geometry::Point;
use ferroui_rendering_contracts::media::IntersectionResult;
use ferroui_rendering_contracts::platform::IHitTestGeometry;
use std::marker::PhantomData;
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Hooks registered by an upper UI layer (such as `ferroui-base`) to manage
/// even non-zero [`OpaqueOwnerSlot`] handles.
pub struct OpaqueOwnerHooks {
    /// Releases the upper-layer weak owner slot identified by `raw`.
    pub drop_opaque: fn(raw: u64),
    /// Clones the upper-layer weak owner slot identified by `raw`, returning a
    /// new even non-zero handle (or `0` if the owner is already dead).
    pub clone_opaque: fn(raw: u64) -> u64,
    /// Queries whether the owner visual has a custom hit test override.
    pub has_custom_hit_test: fn(raw: u64) -> bool,
    /// Invokes the owner's custom point hit test, if any.
    pub custom_hit_test: fn(raw: u64, point: Point) -> Option<bool>,
    /// Invokes the owner's custom geometry hit test, if any.
    pub custom_hit_test_geometry: fn(raw: u64, geometry: &dyn IHitTestGeometry) -> Option<IntersectionResult>,
    /// Resolves the composition visual currently adorned by an adorner owner visual.
    pub adorned_visual: fn(raw: u64) -> Option<Rc<crate::CompositionVisual>>,
    /// Detaches an adorner owner visual from following its adorned target.
    pub unfollow_adorner: fn(raw: u64),
}

static OPAQUE_OWNER_HOOKS: AtomicPtr<OpaqueOwnerHooks> = AtomicPtr::new(ptr::null_mut());

/// Registers the upper-layer opaque owner hooks. Idempotent; subsequent calls
/// overwrite the pointer with the new `'static` table.
pub fn register_opaque_owner_hooks(hooks: &'static OpaqueOwnerHooks) {
    OPAQUE_OWNER_HOOKS.store(hooks as *const OpaqueOwnerHooks as *mut OpaqueOwnerHooks, Ordering::Release);
}

#[inline]
fn hooks() -> Option<&'static OpaqueOwnerHooks> {
    let ptr = OPAQUE_OWNER_HOOKS.load(Ordering::Acquire);
    // SAFETY: `register_opaque_owner_hooks` only stores valid `&'static OpaqueOwnerHooks`.
    unsafe { ptr.as_ref() }
}

/// 8-byte, single-threaded owner slot storing either nothing, a 63-bit
/// standalone client tag, or an opaque UI-layer weak reference handle.
#[repr(transparent)]
pub struct OpaqueOwnerSlot {
    raw: u64,
    _not_send: PhantomData<*const ()>,
}

const _: () = assert!(std::mem::size_of::<OpaqueOwnerSlot>() == 8);

impl OpaqueOwnerSlot {
    /// An empty owner slot (zero drop cost).
    #[inline]
    pub const fn empty() -> Self {
        Self { raw: 0, _not_send: PhantomData }
    }

    /// Creates a slot holding a 63-bit standalone client tag (zero drop cost).
    ///
    /// The top bit of `tag` is truncated to fit in 63 bits.
    #[inline]
    pub const fn from_client_tag(tag: u64) -> Self {
        Self { raw: (tag << 1) | 1, _not_send: PhantomData }
    }

    /// Creates a slot from an even non-zero opaque handle managed by the
    /// registered [`OpaqueOwnerHooks`].
    #[inline]
    pub fn from_opaque_raw(raw: u64) -> Self {
        debug_assert!(raw != 0 && (raw & 1) == 0, "opaque owner handle must be even and non-zero");
        Self { raw, _not_send: PhantomData }
    }

    /// Returns `true` when the slot is empty.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.raw == 0
    }

    /// Returns the 63-bit standalone client tag if this slot holds one.
    #[inline]
    pub const fn client_tag(&self) -> Option<u64> {
        if (self.raw & 1) == 1 {
            Some(self.raw >> 1)
        } else {
            None
        }
    }

    /// Returns the raw even non-zero opaque handle if this slot holds one.
    #[inline]
    pub const fn opaque_raw(&self) -> Option<u64> {
        if self.raw != 0 && (self.raw & 1) == 0 {
            Some(self.raw)
        } else {
            None
        }
    }

    /// Returns the raw 64-bit encoding.
    #[inline]
    pub const fn raw(&self) -> u64 {
        self.raw
    }

    /// Clones this slot (zero cost for empty/client tags; calls
    /// [`OpaqueOwnerHooks::clone_opaque`] for opaque handles).
    #[inline]
    pub fn clone_slot(&self) -> Self {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return Self { raw: self.raw, _not_send: PhantomData };
        }
        Self::clone_opaque_slow(self.raw)
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn clone_opaque_slow(raw: u64) -> Self {
        let cloned = hooks().map_or(0, |h| (h.clone_opaque)(raw));
        Self { raw: cloned, _not_send: PhantomData }
    }

    /// Queries whether the owner has a custom hit test override.
    #[inline]
    pub fn has_custom_hit_test(&self) -> bool {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return false;
        }
        hooks().is_some_and(|h| (h.has_custom_hit_test)(self.raw))
    }

    /// Runs the owner's custom point hit test, if any.
    #[inline]
    pub fn custom_hit_test(&self, point: Point) -> Option<bool> {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return None;
        }
        hooks().and_then(|h| (h.custom_hit_test)(self.raw, point))
    }

    /// Runs the owner's custom geometry hit test, if any.
    #[inline]
    pub fn custom_hit_test_geometry(&self, geometry: &dyn IHitTestGeometry) -> Option<IntersectionResult> {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return None;
        }
        hooks().and_then(|h| (h.custom_hit_test_geometry)(self.raw, geometry))
    }

    /// Resolves the composition visual adorned by this owner when it follows one.
    #[inline]
    pub fn adorned_visual(&self) -> Option<Rc<crate::CompositionVisual>> {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return None;
        }
        hooks().and_then(|h| (h.adorned_visual)(self.raw))
    }

    /// Stops this owner from following an adorned visual.
    #[inline]
    pub fn unfollow_adorner(&self) {
        if self.raw == 0 || (self.raw & 1) == 1 {
            return;
        }
        if let Some(h) = hooks() {
            (h.unfollow_adorner)(self.raw);
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn drop_opaque_slow(raw: u64) {
        if let Some(h) = hooks() {
            (h.drop_opaque)(raw);
        }
    }
}

impl Default for OpaqueOwnerSlot {
    #[inline]
    fn default() -> Self {
        Self::empty()
    }
}

impl Drop for OpaqueOwnerSlot {
    #[inline]
    fn drop(&mut self) {
        let raw = self.raw;
        if raw != 0 && (raw & 1) == 0 {
            Self::drop_opaque_slow(raw);
        }
    }
}

impl std::fmt::Debug for OpaqueOwnerSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.raw == 0 {
            f.write_str("OpaqueOwnerSlot::Empty")
        } else if (self.raw & 1) == 1 {
            f.debug_tuple("OpaqueOwnerSlot::Tag").field(&(self.raw >> 1)).finish()
        } else {
            f.debug_tuple("OpaqueOwnerSlot::Opaque").field(&self.raw).finish()
        }
    }
}
