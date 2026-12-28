//! How many of each kind of object are alive that .NET and FerroUI share: for tests, which compare the numbers before and after.

use ferroui_capi::ferro_handle_count;

/// Writes the numbers in the order of `FerroAlive` in .NET to `out`, as many as `capacity` has room for: how many there are. On another
/// thread than the UI thread only the last one says something: the values of that thread and of none.
///
/// # Safety
/// `out` has room for `capacity` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_alive(out: *mut i64, capacity: i32) -> i32 {
    let (subscriptions, templates, items) = crate::managed::alive();
    let numbers = [
        ferro_handle_count(),
        crate::records::alive() as i64,
        crate::store::alive() as i64,
        subscriptions as i64,
        templates as i64,
        items as i64,
        crate::managed_scroll::alive() as i64,
        crate::managed_text::alive() as i64,
    ];
    for (place, number) in numbers.iter().take(usize::try_from(capacity).unwrap_or(0)).enumerate() {
        // SAFETY: the caller's.
        unsafe { out.add(place).write(*number) };
    }
    numbers.len() as i32
}
