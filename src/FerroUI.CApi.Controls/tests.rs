//! The mapping of each shape of the generated functions, on a UI thread with real objects: handles
//! in and out, C structs both ways, enumerations, optional text out with the two-call buffer, and
//! the checks of the thread, the handle and the class.

use crate::*;
use ferroui_capi::shim::{FerroHandle, FerroStatus};
use ferroui_capi::*;
use ferroui_capi_base::FerroBaseThickness;
use std::sync::mpsc::{channel, Sender};
use std::sync::{LazyLock, Mutex};

type Job = Box<dyn FnOnce() + Send>;

/// The UI thread of the tests: it called `ferro_init` before its first job.
static UI: LazyLock<Mutex<Sender<Job>>> = LazyLock::new(|| {
    let (sender, receiver) = channel::<Job>();
    std::thread::Builder::new()
        .name("ferroui-capi-controls-tests-ui".into())
        .spawn(move || {
            assert_eq!(ferro_init(), FERRO_OK);
            for job in receiver {
                job();
            }
        })
        .expect("the UI thread of the tests starts");
    Mutex::new(sender)
});

/// Runs `body` on the UI thread and returns its result; a failed assertion fails the caller.
fn ui<R: Send + 'static>(body: impl FnOnce() -> R + Send + 'static) -> R {
    let (sender, receiver) = channel();
    let job: Job = Box::new(move || {
        let _ = sender.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)));
    });
    UI.lock()
        .unwrap_or_else(|error| error.into_inner())
        .send(job)
        .expect("the UI thread runs");
    match receiver.recv().expect("the UI thread answers") {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

fn create(type_id: i64) -> FerroHandle {
    let handle = ferro_create(type_id);
    assert_ne!(handle, 0, "the object is created");
    handle
}

#[test]
fn a_constructor_returns_a_handle() {
    ui(|| {
        let mut border: FerroHandle = 0;
        assert_eq!(unsafe { ferro_border_new(&mut border) }, FERRO_OK);
        assert_ne!(border, 0);
        assert_eq!(ferro_release(border), FERRO_OK);
    });
}

#[test]
fn a_c_struct_goes_in_and_comes_back() {
    ui(|| {
        let border = create(ferro_type_border());
        let thickness = FerroBaseThickness {
            left: 1.0,
            top: 2.0,
            right: 3.0,
            bottom: 4.0,
        };
        assert_eq!(
            ferro_border_set_border_thickness(border, thickness),
            FERRO_OK
        );
        let mut read = FerroBaseThickness {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        };
        assert_eq!(
            unsafe { ferro_border_border_thickness(border, &mut read) },
            FERRO_OK
        );
        assert_eq!(read, thickness);
        ferro_release(border);
    });
}

#[test]
fn an_enumeration_is_an_integer_and_an_unknown_value_is_refused() {
    ui(|| {
        let button = create(ferro_type_button());
        let press = enums::click_mode_to(ferroui_controls::ClickMode::Press);
        assert_eq!(ferro_button_set_click_mode(button, press), FERRO_OK);
        let mut read = -1;
        assert_eq!(
            unsafe { ferro_button_click_mode(button, &mut read) },
            FERRO_OK
        );
        assert_eq!(read, press);
        assert_eq!(
            ferro_button_set_click_mode(button, 1_000),
            FERRO_INVALID_ARGUMENT
        );
        ferro_release(button);
    });
}

#[test]
fn an_enumeration_of_the_base_crate_crosses_through_its_area() {
    ui(|| {
        let control = create(ferro_type_content_control());
        let right = ferroui_capi_base::enums::horizontal_alignment_to(
            ferroui_base::layout::HorizontalAlignment::Right,
        );
        assert_eq!(
            ferro_content_control_set_horizontal_content_alignment(control, right),
            FERRO_OK
        );
        let mut read = -1;
        assert_eq!(
            unsafe { ferro_content_control_horizontal_content_alignment(control, &mut read) },
            FERRO_OK
        );
        assert_eq!(read, right);
        ferro_release(control);
    });
}

#[test]
fn optional_text_comes_out_with_the_two_call_form() {
    ui(|| {
        let text_block = create(ferro_type_text_block());
        let mut length = -1;
        let mut present = true;
        // No text yet: present is false, the length 0.
        let status = unsafe {
            ferro_text_block_text(
                text_block,
                std::ptr::null_mut(),
                0,
                &mut length,
                &mut present,
            )
        };
        assert!(status == FERRO_OK || status == FERRO_BUFFER_TOO_SMALL);
        let text = "Hello, C ABI";
        let property = unsafe { ferro_property_id(c"Text".as_ptr(), -1) };
        assert_eq!(
            unsafe {
                ferro_set_str(
                    text_block,
                    property,
                    text.as_ptr().cast(),
                    text.len() as i64,
                )
            },
            FERRO_OK
        );
        // The length first, with no buffer.
        let status = unsafe {
            ferro_text_block_text(
                text_block,
                std::ptr::null_mut(),
                0,
                &mut length,
                &mut present,
            )
        };
        assert_eq!(status, FERRO_BUFFER_TOO_SMALL);
        assert_eq!(length, text.len() as i64);
        assert!(present);
        // Then the text, with its NUL.
        let mut buffer = vec![0u8; length as usize + 1];
        let status = unsafe {
            ferro_text_block_text(
                text_block,
                buffer.as_mut_ptr().cast(),
                buffer.len() as i64,
                &mut length,
                &mut present,
            )
        };
        assert_eq!(status, FERRO_OK);
        assert_eq!(&buffer[..text.len()], text.as_bytes());
        assert_eq!(buffer[text.len()], 0);
        ferro_release(text_block);
    });
}

#[test]
fn the_handle_the_class_and_the_thread_are_checked() {
    let border = ui(|| create(ferro_type_border()));
    // Off the UI thread.
    let mut read = FerroBaseThickness {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
    assert_eq!(
        unsafe { ferro_border_border_thickness(border, &mut read) },
        FERRO_WRONG_THREAD
    );
    ui(move || {
        let mut read = FerroBaseThickness {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        };
        // A handle of another class.
        let button = create(ferro_type_button());
        assert_eq!(
            unsafe { ferro_border_border_thickness(button, &mut read) },
            FERRO_TYPE_MISMATCH
        );
        // A released handle.
        ferro_release(border);
        assert_eq!(
            unsafe { ferro_border_border_thickness(border, &mut read) },
            FERRO_BAD_HANDLE
        );
        // A NULL out-parameter.
        let other = create(ferro_type_border());
        assert_eq!(
            unsafe { ferro_border_border_thickness(other, std::ptr::null_mut()) },
            FERRO_NULL_POINTER
        );
        let status: FerroStatus = ferro_release(other);
        assert_eq!(status, FERRO_OK);
        ferro_release(button);
    });
}

#[test]
fn the_header_declares_every_generated_function() {
    let header = include_str!("include/ferroui_controls.h");
    let code = include_str!("generated.rs");
    let mut count = 0;
    for line in code.lines() {
        let Some(rest) = line
            .strip_prefix("pub unsafe extern \"C\" fn ")
            .or_else(|| line.strip_prefix("pub extern \"C\" fn "))
        else {
            continue;
        };
        let name = rest.split('(').next().unwrap_or_default();
        assert!(
            header.contains(&format!("FerroStatus {name}(")),
            "{name} is not in the header"
        );
        count += 1;
    }
    assert!(count > 0);
}

// ---- the dynamic parts (#2098) ----------------------------------------------------------------

use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, Ordering};

static CLICKS: AtomicI64 = AtomicI64::new(0);
static SEEN_UNHANDLED: AtomicI64 = AtomicI64::new(0);
static RELEASED: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn on_click(user_data: *mut c_void, _sender: FerroHandle, _arg: i64) -> i64 {
    CLICKS.fetch_add(user_data as i64, Ordering::Relaxed);
    // The typed arguments of the event being handled.
    let mut handled = true;
    if unsafe { ferroui_capi_base::ferro_event_routed_event_args_handled(&mut handled) } == FERRO_OK
        && !handled
    {
        SEEN_UNHANDLED.fetch_add(1, Ordering::Relaxed);
    }
    assert_eq!(
        ferroui_capi_base::ferro_event_routed_event_args_set_handled(true),
        FERRO_OK
    );
    0
}

unsafe extern "C" fn release(_user_data: *mut c_void) {
    RELEASED.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn a_typed_subscription_calls_with_user_data_and_reads_the_typed_arguments() {
    ui(|| {
        let button = create(ferro_type_button());
        let mut subscription = 0i64;
        let status = unsafe {
            ferro_button_subscribe_click(
                button,
                Some(on_click),
                7 as *mut c_void,
                Some(release),
                &mut subscription,
            )
        };
        assert_eq!(status, FERRO_OK);
        assert!(subscription > 0);
        let click = unsafe { ferro_event_id(c"Click".as_ptr(), -1) };
        let before = (
            CLICKS.load(Ordering::Relaxed),
            SEEN_UNHANDLED.load(Ordering::Relaxed),
        );
        assert_eq!(ferro_raise(button, click), FERRO_OK);
        assert_eq!(CLICKS.load(Ordering::Relaxed) - before.0, 7);
        assert_eq!(SEEN_UNHANDLED.load(Ordering::Relaxed) - before.1, 1);
        // Outside a handler there is no event to read.
        let mut handled = false;
        assert_eq!(
            unsafe { ferroui_capi_base::ferro_event_routed_event_args_handled(&mut handled) },
            FERRO_INVALID_STATE
        );
        // The end of the subscription releases the user data once.
        let released = RELEASED.load(Ordering::Relaxed);
        assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        assert_eq!(RELEASED.load(Ordering::Relaxed) - released, 1);
        ferro_release(button);
    });
}

#[test]
fn user_data_is_released_when_a_call_with_a_callback_fails() {
    ui(|| {
        let button = create(ferro_type_button());
        let released = RELEASED.load(Ordering::Relaxed);
        // A NULL out-parameter: nothing is subscribed, and the user data is released.
        let status = unsafe {
            ferro_button_subscribe_click(
                button,
                Some(on_click),
                std::ptr::null_mut(),
                Some(release),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(status, FERRO_NULL_POINTER);
        assert_eq!(RELEASED.load(Ordering::Relaxed) - released, 1);
        // A NULL function of a closure parameter: the user data is released too.
        let status = unsafe {
            ferroui_capi_base::ferro_base_register_resting_buffers(
                None,
                std::ptr::null_mut(),
                Some(release),
            )
        };
        assert_eq!(status, FERRO_NULL_POINTER);
        assert_eq!(RELEASED.load(Ordering::Relaxed) - released, 2);
        ferro_release(button);
    });
}

#[test]
fn service_interface_methods_dispatch_through_opaque_trait_handles() {
    ui(|| {
        let button = create(ferro_type_button());
        let mut clickable: FerroHandle = 0;
        assert_eq!(
            unsafe { ferro_controls_as_clickable_control(button, &mut clickable) },
            FERRO_OK
        );
        assert_ne!(clickable, 0);
        let mut enabled = false;
        assert_eq!(
            unsafe {
                ferroui_capi_base::ferro_i_clickable_control_is_effectively_enabled(
                    clickable,
                    &mut enabled,
                )
            },
            FERRO_OK
        );
        assert!(enabled);
        assert_eq!(ferroui_capi_base::ferro_opaque_release(clickable), FERRO_OK);
        assert_eq!(
            unsafe {
                ferroui_capi_base::ferro_i_clickable_control_is_effectively_enabled(
                    clickable,
                    &mut enabled,
                )
            },
            FERRO_BAD_HANDLE
        );
        ferro_release(button);
    });
}

#[test]
fn the_functions_of_an_interface_take_an_object_that_implements_it() {
    use ferroui_capi_base::opaque::{register_view, Seen};
    use ferroui_controls::primitives::{as_logical_scrollable, ILogicalScrollable};
    use std::cell::Cell;
    use std::ffi::c_void;

    unsafe extern "C" fn count(data: *mut c_void) {
        // SAFETY: the data of the handler is the counter of the test, which outlives the subscription.
        let counter = unsafe { &*data.cast::<Cell<i32>>() };
        counter.set(counter.get() + 1);
    }

    ui(|| {
        let (mut presenter, mut border): (FerroHandle, FerroHandle) = (0, 0);
        assert_eq!(unsafe { ferro_items_presenter_new(&mut presenter) }, FERRO_OK);
        assert_eq!(unsafe { ferro_border_new(&mut border) }, FERRO_OK);
        assert_eq!(ferro_i_logical_scrollable_raise_scroll_invalidated(presenter), FERRO_TYPE_MISMATCH);

        register_view::<dyn ILogicalScrollable>(|object| as_logical_scrollable(object).map(Seen::Own));
        let told = Cell::new(0);
        let mut heard: FerroHandle = 0;
        let data = std::ptr::from_ref(&told).cast_mut().cast();
        // SAFETY: the counter lives longer than the subscription, and both places can be written.
        let status = unsafe { ferro_i_logical_scrollable_scroll_invalidated(presenter, Some(count), data, None, &mut heard) };
        assert_eq!(status, FERRO_OK);
        assert_eq!(ferro_i_logical_scrollable_raise_scroll_invalidated(presenter), FERRO_OK);
        assert_eq!(told.get(), 1);
        let mut is_enabled = true;
        assert_eq!(unsafe { ferro_i_logical_scrollable_is_logical_scroll_enabled(presenter, &mut is_enabled) }, FERRO_OK);
        assert!(!is_enabled);
        // One that does not implement it is refused as before, and so is one that is gone.
        assert_eq!(ferro_i_logical_scrollable_raise_scroll_invalidated(border), FERRO_TYPE_MISMATCH);
        assert_eq!(ferroui_capi_base::ferro_opaque_release(heard), FERRO_OK);
        assert_eq!(ferro_release(border), FERRO_OK);
        assert_eq!(ferro_release(presenter), FERRO_OK);
        assert_eq!(ferro_i_logical_scrollable_raise_scroll_invalidated(presenter), FERRO_BAD_HANDLE);
    });
}
