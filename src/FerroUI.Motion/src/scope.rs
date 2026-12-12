//! Scoped motion lifecycle manager (`MotionScope`) with reduced-motion media matching
//! and deterministic revert-on-drop cleanup.

use crate::compositor::CompositorBinding;

/// Media / accessibility context evaluated by a `MotionScope`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScopeMediaContext {
    pub reduced_motion: bool,
    pub viewport_width: u32,
    pub viewport_height: u32,
}

/// Manages a group of live compositor bindings and reverts/stops them when disposed.
pub struct MotionScope {
    pub name: String,
    pub media: ScopeMediaContext,
    bindings: Vec<CompositorBinding>,
    cleanup_callbacks: Vec<Box<dyn FnOnce()>>,
}

impl MotionScope {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            media: ScopeMediaContext::default(),
            bindings: Vec::new(),
            cleanup_callbacks: Vec::new(),
        }
    }

    pub fn with_media(mut self, media: ScopeMediaContext) -> Self {
        self.media = media;
        self
    }

    pub fn reduced_motion(&self) -> bool {
        self.media.reduced_motion
    }

    /// Registers a live compositor binding inside this scope.
    pub fn track(&mut self, binding: CompositorBinding) {
        if self.media.reduced_motion {
            binding.seek_ms(binding.total_duration_ms);
            binding.pause();
        }
        self.bindings.push(binding);
    }

    /// Registers a custom cleanup closure executed when `revert()` or `Drop` runs.
    pub fn on_revert(&mut self, callback: impl FnOnce() + 'static) {
        self.cleanup_callbacks.push(Box::new(callback));
    }

    pub fn binding_count(&self) -> usize {
        self.bindings.len()
    }

    /// Stops and clears all bindings and runs registered revert callbacks.
    pub fn revert(&mut self) {
        for binding in self.bindings.drain(..) {
            binding.stop();
        }
        for cb in self.cleanup_callbacks.drain(..) {
            cb();
        }
    }
}

impl Drop for MotionScope {
    fn drop(&mut self) {
        self.revert();
    }
}
