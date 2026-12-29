//! Hooks and extension traits bridging brushes, pens, transforms, and gradient
//! stops to compositor render resources without depending on `ferroui-base`.

use crate::brushes::CompositionBrush;
use crate::drawing::ICompositionRenderResource;
use crate::CompositionGradientStop;
use ferroui_rendering_contracts::media::immutable::ImmutableGradientStop;
use ferroui_rendering_contracts::media::{IBrush, IGradientStop, IPen, ITransform};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Extension trait for downcasting an [`IBrush`] to a [`CompositionBrush`].
pub trait BrushCompositionExt {
    /// Returns this brush as a [`CompositionBrush`], if it is one.
    fn as_composition_brush(&self) -> Option<&CompositionBrush>;
}

impl BrushCompositionExt for dyn IBrush + '_ {
    #[inline]
    fn as_composition_brush(&self) -> Option<&CompositionBrush> {
        self.as_any().downcast_ref::<CompositionBrush>()
    }
}

/// Extension trait for downcasting an [`IGradientStop`] to a
/// [`CompositionGradientStop`] or querying immutability.
pub trait GradientStopCompositionExt {
    /// Returns this stop as a [`CompositionGradientStop`], if it is one.
    fn as_composition_gradient_stop(&self) -> Option<&CompositionGradientStop>;

    /// Returns `true` when this stop is immutable and safe to send to the
    /// render thread directly.
    fn is_immutable_gradient_stop(&self) -> bool;
}

impl GradientStopCompositionExt for dyn IGradientStop + '_ {
    #[inline]
    fn as_composition_gradient_stop(&self) -> Option<&CompositionGradientStop> {
        self.as_any()?.downcast_ref::<CompositionGradientStop>()
    }

    #[inline]
    fn is_immutable_gradient_stop(&self) -> bool {
        self.as_any().is_some_and(|any| any.is::<ImmutableGradientStop>())
    }
}

/// Registered hooks allowing an upper UI layer (such as `ferroui-base`) to
/// resolve mutable UI brushes, pens, and transforms into
/// [`ICompositionRenderResource`]s without `ferroui-compositor` depending on
/// `ferroui-base`.
///
/// The hot path checks `as_immutable_brush()` / `as_composition_brush()` /
/// `as_immutable_pen()` first, so standalone and immutable resources never
/// call into these hooks.
pub struct MutableResourceHooks {
    pub brush_render_resource: fn(&dyn IBrush) -> Option<&dyn ICompositionRenderResource>,
    pub pen_render_resource: fn(&dyn IPen) -> Option<&dyn ICompositionRenderResource>,
    pub transform_render_resource: fn(&dyn ITransform) -> Option<&dyn ICompositionRenderResource>,
}

static MUTABLE_RESOURCE_HOOKS: AtomicPtr<MutableResourceHooks> = AtomicPtr::new(ptr::null_mut());

/// Registers the upper-layer mutable resource hooks.
pub fn register_mutable_resource_hooks(hooks: &'static MutableResourceHooks) {
    MUTABLE_RESOURCE_HOOKS.store(hooks as *const MutableResourceHooks as *mut MutableResourceHooks, Ordering::Release);
}

#[inline]
fn mutable_hooks() -> Option<&'static MutableResourceHooks> {
    let ptr = MUTABLE_RESOURCE_HOOKS.load(Ordering::Acquire);
    // SAFETY: `register_mutable_resource_hooks` only stores valid `&'static MutableResourceHooks`.
    unsafe { ptr.as_ref() }
}

/// Resolves a mutable UI brush to its [`ICompositionRenderResource`], if any.
#[inline]
pub fn resolve_brush_render_resource(brush: &dyn IBrush) -> Option<&dyn ICompositionRenderResource> {
    mutable_hooks().and_then(|h| (h.brush_render_resource)(brush))
}

/// Resolves a mutable UI pen to its [`ICompositionRenderResource`], if any.
#[inline]
pub fn resolve_pen_render_resource(pen: &dyn IPen) -> Option<&dyn ICompositionRenderResource> {
    mutable_hooks().and_then(|h| (h.pen_render_resource)(pen))
}

/// Resolves a mutable UI transform to its [`ICompositionRenderResource`], if any.
#[inline]
pub fn resolve_transform_render_resource(transform: &dyn ITransform) -> Option<&dyn ICompositionRenderResource> {
    mutable_hooks().and_then(|h| (h.transform_render_resource)(transform))
}
