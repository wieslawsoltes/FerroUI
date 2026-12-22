//! The options of the platform without a screen for .NET, by the rules of [`crate::members`].
//!
//! The platform reads them where the application changes them: they belong to no thread, and there is one copy.

use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::{opaque, FerroBasePixelFormat};
use ferroui_headless::{FerroHeadlessPlatformOptions, IHeadlessTouchPointer, SharedHeadlessOptions};

/// The options behind a handle.
pub(crate) fn options(this: FerroHandle) -> Outcome<SharedHeadlessOptions> {
    opaque::with::<SharedHeadlessOptions, _>(this, |options| Ok(options.clone()))
}

/// Reads one of the options.
///
/// # Safety
/// `out` can be written.
unsafe fn read<T>(this: FerroHandle, out: *mut T, value: impl FnOnce(&FerroHeadlessPlatformOptions) -> T) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(value(&options(this)?.read()));
        Ok(())
    })
}

/// Changes one of the options.
fn change(this: FerroHandle, change: impl FnOnce(&mut FerroHeadlessPlatformOptions)) -> FerroStatus {
    shim::run(|| {
        change(&mut options(this)?.write());
        Ok(())
    })
}

/// The options nobody changed. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_new(out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::insert_value(SharedHeadlessOptions::default()));
        Ok(())
    })
}

/// How many frames a second are rendered. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_fps(this: FerroHandle, out: *mut i32) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.fps) }
}

/// Says how many frames a second are rendered. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_fps(this: FerroHandle, value: i32) -> FerroStatus {
    change(this, |options| options.fps = value)
}

/// Whether frames are rendered on the UI thread. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_should_render_on_ui_thread(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.should_render_on_ui_thread) }
}

/// Says whether frames are rendered on the UI thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_should_render_on_ui_thread(this: FerroHandle, value: bool) -> FerroStatus {
    change(this, |options| options.should_render_on_ui_thread = value)
}

/// Whether nothing is drawn. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_use_headless_drawing(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.use_headless_drawing) }
}

/// Says whether nothing is drawn. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_use_headless_drawing(this: FerroHandle, value: bool) -> FerroStatus {
    change(this, |options| options.use_headless_drawing = value)
}

/// Whether popups lie in their window. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_overlay_popups(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.overlay_popups) }
}

/// Says whether popups lie in their window. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_overlay_popups(this: FerroHandle, value: bool) -> FerroStatus {
    change(this, |options| options.overlay_popups = value)
}

/// Whether a window can be moved. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_supports_window_positioning(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.supports_window_positioning) }
}

/// Says whether a window can be moved. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_supports_window_positioning(this: FerroHandle, value: bool) -> FerroStatus {
    change(this, |options| options.supports_window_positioning = value)
}

/// Whether places on the screen are in units, not in pixels. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_use_logical_desktop_coordinates(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| options.use_logical_desktop_coordinates) }
}

/// Says whether places on the screen are in units, not in pixels. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_use_logical_desktop_coordinates(this: FerroHandle, value: bool) -> FerroStatus {
    change(this, |options| options.use_logical_desktop_coordinates = value)
}

/// The format of the pixels of a window. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_frame_buffer_format(this: FerroHandle, out: *mut FerroBasePixelFormat) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |options| FerroBasePixelFormat::from_rust(&options.frame_buffer_format)) }
}

/// Says the format of the pixels of a window. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_frame_buffer_format(this: FerroHandle, value: FerroBasePixelFormat) -> FerroStatus {
    shim::run(|| {
        let format = value.into_rust()?;
        options(this)?.write().frame_buffer_format = format;
        Ok(())
    })
}

/// Whether all windows have one mouse; it is not present where nobody said so. Any thread.
///
/// # Safety
/// `out` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_headless_platform_options_use_shared_mouse_device(this: FerroHandle, out: *mut bool, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (out, present) = unsafe { (shim::out(out)?, shim::out(present)?) };
        let value = options(this)?.read().use_shared_mouse_device;
        present.set(value.is_some());
        out.set(value.unwrap_or_default());
        Ok(())
    })
}

/// Says whether all windows have one mouse, or that nobody says so. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_headless_platform_options_set_use_shared_mouse_device(this: FerroHandle, has_value: bool, value: bool) -> FerroStatus {
    change(this, |options| options.use_shared_mouse_device = has_value.then_some(value))
}

/// Ends a touch: one that was not lifted is cancelled. The C ABI has the same for any `IDisposable`, but the handle stands for the touch only. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_headless_touch_pointer_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        opaque::with_dyn::<dyn IHeadlessTouchPointer, _>(this, |touch| {
            touch.dispose();
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_capi_base::ferro_opaque_release;

    /// The laws of `FerroLean.Bindings.Avalonia.SharedOptions` on random histories: a change is seen by the next read, of the application and of
    /// the platform, and nothing is read or changed through the handle of an object that is gone.
    #[test]
    fn a_change_is_seen_by_the_next_read_until_the_object_is_gone() {
        struct Known {
            handle: FerroHandle,
            platform: SharedHeadlessOptions,
            fps: i32,
            is_there: bool,
        }
        fn fps(handle: FerroHandle) -> Option<i32> {
            let mut value = -1;
            // SAFETY: the result lives here.
            let status = unsafe { ferro_avalonia_ferro_headless_platform_options_fps(handle, &mut value) };
            (status == 0).then_some(value)
        }
        let mut seed = 2380_u32;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };
        let mut all = Vec::<Known>::new();
        for _ in 0..4_000 {
            let step = random(16);
            if all.is_empty() || step == 0 {
                let mut handle = 0;
                // SAFETY: the result lives here.
                assert_eq!(unsafe { ferro_avalonia_ferro_headless_platform_options_new(&mut handle) }, 0);
                assert!(all.iter().all(|known| known.handle != handle));
                all.push(Known { handle, platform: options(handle).ok().unwrap(), fps: 60, is_there: true });
                continue;
            }
            let at = random(all.len());
            let known = &mut all[at];
            if step == 1 {
                assert_eq!(ferro_opaque_release(known.handle) == 0, known.is_there);
                known.is_there = false;
            } else if step < 9 {
                let value = random(1_000) as i32;
                assert_eq!(ferro_avalonia_ferro_headless_platform_options_set_fps(known.handle, value) == 0, known.is_there);
                known.fps = if known.is_there { value } else { known.fps };
            }
            for known in &all {
                assert_eq!(fps(known.handle), known.is_there.then_some(known.fps));
                assert_eq!(known.platform.read().fps, known.fps);
            }
        }
        for known in all.iter().filter(|known| known.is_there) {
            ferro_opaque_release(known.handle);
        }
    }
}
