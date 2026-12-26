//! What [`HeldPixels`] is without a language binding (`held_pixels.rs`): nothing. A lock keeps nobody out here.

use std::sync::Arc;

/// Who has the pixels of a bitmap: nobody asks in a program that is all Rust.
#[derive(Default)]
#[doc(hidden)]
pub struct HeldPixels(());

/// The pixels of a bitmap in the hands of this thread.
#[doc(hidden)]
pub struct Held(());

impl HeldPixels {
    /// Has the pixels for this thread until the result is dropped.
    #[inline(always)]
    pub fn enter(&self) -> Held {
        Held(())
    }

    /// Whether the binding gave the pixels back since this was asked last. Only who has them asks.
    #[inline(always)]
    pub fn were_written(&self) -> bool {
        false
    }

    /// What is drawn from pixels in memory: the pixels themselves, of which who writes next gives itself a copy first (`Arc::make_mut`).
    #[inline(always)]
    pub fn drawn<T: Clone>(&self, pixels: &Arc<T>) -> Arc<T> {
        Arc::clone(pixels)
    }

    /// How often the binding gave them back.
    #[inline(always)]
    pub fn version(&self) -> i32 {
        0
    }
}

/// Nothing: no language binding asks for them here.
#[doc(hidden)]
#[macro_export]
macro_rules! pixels_stay {
    ($($field:tt)+) => {};
}
