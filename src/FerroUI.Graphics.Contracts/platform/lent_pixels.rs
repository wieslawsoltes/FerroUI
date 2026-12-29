use std::cell::Cell;
use std::ptr::NonNull;

/// Where the pixels are that a framebuffer lends just now ([`ILockedFramebuffer::with_data`](super::ILockedFramebuffer::with_data)). Their lock or their borrow
/// is taken then: who writes them and asks for their address gets it from here.
#[derive(Default)]
#[doc(hidden)]
pub struct LentPixels(Cell<Option<NonNull<u8>>>);

impl LentPixels {
    /// Lends the pixels to `access`.
    pub fn lend(&self, pixels: &mut [u8], access: &mut dyn FnMut(&mut [u8])) {
        /// Also where `access` panics.
        struct Back<'a>(&'a LentPixels);

        impl Drop for Back<'_> {
            fn drop(&mut self) {
                self.0 .0.set(None);
            }
        }

        self.0.set(NonNull::new(pixels.as_mut_ptr()));
        let _back = Back(self);
        access(pixels);
    }

    /// The address of the pixels while they are lent.
    pub fn address(&self) -> Option<*mut u8> {
        self.0.get().map(NonNull::as_ptr)
    }
}
