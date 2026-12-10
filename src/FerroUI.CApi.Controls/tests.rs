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
    UI.lock().unwrap_or_else(|error| error.into_inner()).send(job).expect("the UI thread runs");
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
        let thickness = FerroBaseThickness { left: 1.0, top: 2.0, right: 3.0, bottom: 4.0 };
        assert_eq!(ferro_border_set_border_thickness(border, thickness), FERRO_OK);
        let mut read = FerroBaseThickness { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
        assert_eq!(unsafe { ferro_border_border_thickness(border, &mut read) }, FERRO_OK);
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
        assert_eq!(unsafe { ferro_button_click_mode(button, &mut read) }, FERRO_OK);
        assert_eq!(read, press);
        assert_eq!(ferro_button_set_click_mode(button, 1_000), FERRO_INVALID_ARGUMENT);
        ferro_release(button);
    });
}

#[test]
fn an_enumeration_of_the_base_crate_crosses_through_its_area() {
    ui(|| {
        let control = create(ferro_type_content_control());
        let right = ferroui_capi_base::enums::horizontal_alignment_to(ferroui_base::layout::HorizontalAlignment::Right);
        assert_eq!(ferro_content_control_set_horizontal_content_alignment(control, right), FERRO_OK);
        let mut read = -1;
        assert_eq!(unsafe { ferro_content_control_horizontal_content_alignment(control, &mut read) }, FERRO_OK);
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
        let status = unsafe { ferro_text_block_text(text_block, std::ptr::null_mut(), 0, &mut length, &mut present) };
        assert!(status == FERRO_OK || status == FERRO_BUFFER_TOO_SMALL);
        let text = "Hello, C ABI";
        let property = unsafe { ferro_property_id(c"Text".as_ptr(), -1) };
        assert_eq!(unsafe { ferro_set_str(text_block, property, text.as_ptr().cast(), text.len() as i64) }, FERRO_OK);
        // The length first, with no buffer.
        let status = unsafe { ferro_text_block_text(text_block, std::ptr::null_mut(), 0, &mut length, &mut present) };
        assert_eq!(status, FERRO_BUFFER_TOO_SMALL);
        assert_eq!(length, text.len() as i64);
        assert!(present);
        // Then the text, with its NUL.
        let mut buffer = vec![0u8; length as usize + 1];
        let status = unsafe {
            ferro_text_block_text(text_block, buffer.as_mut_ptr().cast(), buffer.len() as i64, &mut length, &mut present)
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
    let mut read = FerroBaseThickness { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
    assert_eq!(unsafe { ferro_border_border_thickness(border, &mut read) }, FERRO_WRONG_THREAD);
    ui(move || {
        let mut read = FerroBaseThickness { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
        // A handle of another class.
        let button = create(ferro_type_button());
        assert_eq!(unsafe { ferro_border_border_thickness(button, &mut read) }, FERRO_TYPE_MISMATCH);
        // A released handle.
        ferro_release(border);
        assert_eq!(unsafe { ferro_border_border_thickness(border, &mut read) }, FERRO_BAD_HANDLE);
        // A NULL out-parameter.
        let other = create(ferro_type_border());
        assert_eq!(unsafe { ferro_border_border_thickness(other, std::ptr::null_mut()) }, FERRO_NULL_POINTER);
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
        let Some(rest) = line.strip_prefix("pub unsafe extern \"C\" fn ").or_else(|| line.strip_prefix("pub extern \"C\" fn ")) else {
            continue;
        };
        let name = rest.split('(').next().unwrap_or_default();
        assert!(header.contains(&format!("FerroStatus {name}(")), "{name} is not in the header");
        count += 1;
    }
    assert!(count > 0);
}
