//! Sequences shared with the language without a copy (docs/c-abi-generator.md, section 8; #2097):
//! the views the generated functions hand out for a sequence they return.
//!
//! **A view** ([`FerroSlice`]) is the address of the first item, the number of items, the size of
//! one item and a token: the memory is owned by the view (the vector the framework returned is
//! moved into it, not copied) and stays valid and unchanged until [`ferro_slice_release`]. The
//! token has the generation of its slot in its high 32 bits, as a handle has: a token that was
//! released is a checked error ([`FERRO_NOT_FOUND`]), never a dangling view.
//!
//! The generated functions that return a sequence come in two forms: the caller's buffer
//! (`T* buffer, int64_t capacity, int64_t* count`, the two-call form, for a language that must own
//! its memory) and the view (`_view`, `FerroSlice* out`), which moves the result into the view.
//!
//! A view belongs to the thread that made it. The views are a part of the `base` area, which every area uses, so one table serves them all;
//! a library without generated functions has none of this.

use ferroui_capi::shim::{
    self, FerroBuffer, FerroHandle, FerroStatus, Out, Outcome, FERRO_NOT_FOUND,
};
use std::any::Any;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

/// A sequence owned by the ABI until [`ferro_slice_release`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroSlice {
    /// The first item.
    pub data: *const c_void,
    /// The number of items.
    pub count: i64,
    /// The size of one item in bytes.
    pub item_size: i64,
    /// The token of the view, for [`ferro_slice_release`]; its high 32 bits are a generation.
    pub token: i64,
}

struct Slot {
    generation: u32,
    items: Option<Box<dyn Any>>,
}

#[derive(Default)]
struct Slots {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

ferroui_base::ferro_thread_local! {
    /// The views of the thread.
    static SLOTS: RefCell<Slots> = RefCell::new(Slots::default());
}

/// Moves `items` into a view and describes it in `out`.
pub fn view<T: 'static>(items: Vec<T>, out: Out<FerroSlice>) -> Outcome<()> {
    let data = items.as_ptr().cast::<c_void>();
    let count = shim::count(items.len());
    let token = SLOTS.with_borrow_mut(|slots| {
        let index = match slots.free.pop() {
            Some(index) => index as usize,
            None => {
                slots.slots.push(Slot {
                    generation: 1,
                    items: None,
                });
                slots.slots.len() - 1
            }
        };
        let slot = &mut slots.slots[index];
        slot.items = Some(Box::new(items));
        (i64::from(slot.generation) << 32) | (index as i64 + 1)
    });
    out.set(FerroSlice {
        data,
        count,
        item_size: std::mem::size_of::<T>() as i64,
        token,
    });
    Ok(())
}

/// Releases a view: its memory is freed and its token is no longer valid. On the thread that
/// made the view (a function of a value works on any thread; one of the UI thread makes its
/// views there).
#[no_mangle]
pub extern "C" fn ferro_slice_release(token: i64) -> FerroStatus {
    shim::run(|| {
        let taken = SLOTS.with_borrow_mut(|slots| {
            let token = u64::try_from(token).ok()?;
            let index = usize::try_from(token & 0xFFFF_FFFF).ok()?.checked_sub(1)?;
            let slot = slots
                .slots
                .get_mut(index)
                .filter(|slot| slot.generation == (token >> 32) as u32)?;
            let items = slot.items.take()?;
            slot.generation = slot.generation.wrapping_add(1).max(1);
            slots.free.push(index as u32);
            Some(items)
        });
        // Dropped outside the table.
        match taken {
            Some(items) => {
                drop(items);
                Ok(())
            }
            None => Err(shim::fault(
                FERRO_NOT_FOUND,
                "the view was released or never issued",
            )),
        }
    })
}

/// Inserts a locked framebuffer as an opaque handle and fills `buffer_out` with its zero-copy
/// [`FerroBuffer`] descriptor (#2069, #2097).
#[inline]
pub fn lock_framebuffer_buffer(
    framebuffer: Rc<dyn ferroui_base::platform::ILockedFramebuffer>,
    lock_out: Out<FerroHandle>,
    buffer_out: Out<FerroBuffer>,
) {
    let descriptor = shim::framebuffer_descriptor(framebuffer.as_ref(), 1);
    let handle = crate::opaque::insert_rc_dyn::<dyn ferroui_base::platform::ILockedFramebuffer>(
        framebuffer,
    );
    lock_out.set(handle);
    buffer_out.set(descriptor);
}

/// Describes a locked framebuffer opaque handle (`ferro_writeable_bitmap_lock`,
/// `ferro_i_readable_bitmap_impl_lock`, `ferro_i_framebuffer_render_target_lock`) in a zero-copy
/// [`FerroBuffer`] descriptor without copying pixels (#2069, #2097). The pointer stays valid until
/// the framebuffer handle is disposed/released. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_framebuffer_buffer(
    framebuffer: FerroHandle,
    out: *mut FerroBuffer,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        crate::opaque::with_dyn::<dyn ferroui_base::platform::ILockedFramebuffer, _>(
            framebuffer,
            |fb| {
                out.set(shim::framebuffer_descriptor(fb, 1));
                Ok(())
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_lives_until_its_release_and_a_stale_token_is_refused() {
        std::thread::spawn(|| {
            let mut slice = FerroSlice {
                data: std::ptr::null(),
                count: 0,
                item_size: 0,
                token: 0,
            };
            let out = unsafe { shim::out(&mut slice) }
                .ok()
                .expect("an out-parameter");
            assert!(view(vec![1.0f64, 2.0, 3.0], out).is_ok());
            assert_eq!(slice.count, 3);
            assert_eq!(slice.item_size, 8);
            // SAFETY: the view holds three numbers until it is released.
            let items = unsafe { std::slice::from_raw_parts(slice.data.cast::<f64>(), 3) };
            assert_eq!(items, [1.0, 2.0, 3.0]);
            assert_eq!(ferro_slice_release(slice.token), shim::FERRO_OK);
            assert_eq!(ferro_slice_release(slice.token), FERRO_NOT_FOUND);
            assert!(ferro_slice_release(0) < 0);
        })
        .join()
        .expect("the test thread");
    }
}
