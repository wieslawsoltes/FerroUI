//! The memory shapes of the generated functions (#2097): a sequence in with no copy, a sequence
//! changed in place, and a sequence out in the caller's buffer (the two-call form) and as a view.

use crate::*;
use ferroui_base::media::effects::library::SharpenEffect;
use ferroui_base::media::text_formatting::unicode::BidiAlgorithm;
use ferroui_capi::*;

#[test]
fn a_sequence_goes_in_with_no_copy() {
    for text in ["plain text", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}", ""] {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut answer = false;
        let status = unsafe {
            ferro_bidi_algorithm_is_left_to_right_text(
                units.as_ptr(),
                units.len() as i64,
                &mut answer,
            )
        };
        assert_eq!(status, FERRO_OK);
        assert_eq!(
            answer,
            BidiAlgorithm::is_left_to_right_text(&units),
            "{text}"
        );
    }
    let mut answer = false;
    // NULL with a count is refused; NULL with none is the empty sequence.
    assert_eq!(
        unsafe { ferro_bidi_algorithm_is_left_to_right_text(std::ptr::null(), 3, &mut answer) },
        FERRO_NULL_POINTER
    );
    assert_eq!(
        unsafe { ferro_bidi_algorithm_is_left_to_right_text(std::ptr::null(), 0, &mut answer) },
        FERRO_OK
    );
    assert_eq!(
        unsafe { ferro_bidi_algorithm_is_left_to_right_text(std::ptr::null(), -1, &mut answer) },
        FERRO_INVALID_ARGUMENT
    );
}

#[test]
fn a_sequence_comes_out_in_the_buffer_of_the_caller() {
    let effect = FerroBaseSharpenEffect { strength: 1.5 };
    let expected = SharpenEffect { strength: 1.5 }.kernel();
    // The count first, with no buffer.
    let mut count = -1;
    let status =
        unsafe { ferro_sharpen_effect_kernel(&effect, std::ptr::null_mut(), 0, &mut count) };
    assert_eq!(status, FERRO_BUFFER_TOO_SMALL);
    assert_eq!(count, expected.len() as i64);
    // A buffer that is too small is not written.
    let mut small = [0.0f32; 4];
    let status = unsafe {
        ferro_sharpen_effect_kernel(&effect, small.as_mut_ptr(), small.len() as i64, &mut count)
    };
    assert_eq!(status, FERRO_BUFFER_TOO_SMALL);
    assert_eq!(small, [0.0; 4]);
    // Then the items.
    let mut buffer = vec![0.0f32; count as usize];
    let status = unsafe {
        ferro_sharpen_effect_kernel(
            &effect,
            buffer.as_mut_ptr(),
            buffer.len() as i64,
            &mut count,
        )
    };
    assert_eq!(status, FERRO_OK);
    assert_eq!(buffer, expected);
}

#[test]
fn a_sequence_comes_out_as_a_view_until_its_release() {
    let effect = FerroBaseSharpenEffect { strength: 0.5 };
    let expected = SharpenEffect { strength: 0.5 }.kernel();
    let mut slice = FerroSlice {
        data: std::ptr::null(),
        count: 0,
        item_size: 0,
        token: 0,
    };
    assert_eq!(
        unsafe { ferro_sharpen_effect_kernel_view(&effect, &mut slice) },
        FERRO_OK
    );
    assert_eq!(slice.count, expected.len() as i64);
    assert_eq!(slice.item_size, std::mem::size_of::<f32>() as i64);
    // SAFETY: the view holds `count` numbers until it is released.
    let items =
        unsafe { std::slice::from_raw_parts(slice.data.cast::<f32>(), slice.count as usize) };
    assert_eq!(items, expected);
    assert_eq!(ferro_slice_release(slice.token), FERRO_OK);
    assert_eq!(
        ferro_slice_release(slice.token),
        FERRO_NOT_FOUND,
        "a released view is a checked error"
    );
}

#[test]
fn opaque_struct_constructor_method_retain_and_release() {
    let name = "Inter";
    let mut handle: FerroHandle = 0;
    assert_eq!(
        unsafe { ferro_font_family_new(name.as_ptr().cast(), name.len() as i64, &mut handle) },
        FERRO_OK
    );
    assert_ne!(handle, 0);

    let mut length = -1i64;
    assert_eq!(
        unsafe { ferro_font_family_name(handle, std::ptr::null_mut(), 0, &mut length) },
        FERRO_BUFFER_TOO_SMALL
    );
    assert_eq!(length, name.len() as i64);
    let mut buffer = vec![0u8; length as usize + 1];
    assert_eq!(
        unsafe {
            ferro_font_family_name(
                handle,
                buffer.as_mut_ptr().cast(),
                buffer.len() as i64,
                &mut length,
            )
        },
        FERRO_OK
    );
    assert_eq!(&buffer[..name.len()], name.as_bytes());
    assert_eq!(buffer[name.len()], 0);

    // Retain keeps the opaque handle alive across the first release; the second retires it.
    assert_eq!(ferro_opaque_retain(handle), FERRO_OK);
    assert_eq!(ferro_opaque_release(handle), FERRO_OK);
    assert_eq!(
        unsafe { ferro_font_family_name(handle, std::ptr::null_mut(), 0, &mut length) },
        FERRO_BUFFER_TOO_SMALL
    );
    assert_eq!(ferro_opaque_release(handle), FERRO_OK);
    assert_eq!(
        unsafe { ferro_font_family_name(handle, std::ptr::null_mut(), 0, &mut length) },
        FERRO_BAD_HANDLE
    );
    assert_eq!(ferro_opaque_release(handle), FERRO_BAD_HANDLE);
}

/// One function gives a value and another takes a share of it: the caller has one handle for both, and changes the value
/// again when nobody else has a share.
#[test]
fn a_value_of_a_handle_is_shared_when_a_function_asks_for_it() {
    let mut names: FerroHandle = 0;
    assert_eq!(unsafe { ferro_key_gesture_format_info_apple(&mut names) }, FERRO_OK);
    let mut same: FerroHandle = 0;
    assert_eq!(
        unsafe { ferro_key_gesture_format_info_get_instance(names, &mut same) },
        FERRO_OK
    );
    assert_eq!(ferro_opaque_release(same), FERRO_OK);
    assert_eq!(ferro_opaque_release(names), FERRO_OK);

    let handle = opaque::insert(vec![1, 2]);
    let share = opaque::get_rc::<Vec<i32>>(handle).ok().unwrap();
    assert!(std::rc::Rc::ptr_eq(&share, &opaque::get_rc::<Vec<i32>>(handle).ok().unwrap()));
    let grow = || opaque::with_mut::<Vec<i32>, _>(handle, |list| Ok(list.push(3))).is_ok();
    assert!(!grow() && opaque::take::<Vec<i32>>(handle).is_err());
    drop(share);
    assert!(grow());
    assert_eq!(opaque::take::<Vec<i32>>(handle).ok(), Some(vec![1, 2, 3]));
    assert!(opaque::get_rc::<Vec<i32>>(handle).is_err());
}

#[test]
fn associated_constant_getters_return_framework_values() {
    let mut zero = FerroBaseVector { x: 9.0, y: 9.0 };
    assert_eq!(unsafe { ferro_vector_zero(&mut zero) }, FERRO_OK);
    assert_eq!(zero.x, 0.0);
    assert_eq!(zero.y, 0.0);

    let mut unit_x = FerroBaseVector { x: 0.0, y: 9.0 };
    assert_eq!(unsafe { ferro_vector_unit_x(&mut unit_x) }, FERRO_OK);
    assert_eq!(unit_x.x, 1.0);
    assert_eq!(unit_x.y, 0.0);
}

#[test]
fn static_reference_handles_cross_generated_accessors() {
    let handle = opaque::insert_static(ferroui_base::Visual::TYPE);
    let mut length = -1i64;
    assert_eq!(
        unsafe { ferro_type_info_name(handle, std::ptr::null_mut(), 0, &mut length) },
        FERRO_BUFFER_TOO_SMALL
    );
    let mut buffer = vec![0u8; length as usize + 1];
    assert_eq!(
        unsafe {
            ferro_type_info_name(
                handle,
                buffer.as_mut_ptr().cast(),
                buffer.len() as i64,
                &mut length,
            )
        },
        FERRO_OK
    );
    assert_eq!(&buffer[..length as usize], b"Visual");
    assert_eq!(ferro_opaque_release(handle), FERRO_OK);
    assert_eq!(
        unsafe { ferro_type_info_name(handle, std::ptr::null_mut(), 0, &mut length) },
        FERRO_BAD_HANDLE
    );
}

#[test]
fn trait_object_handles_support_base_view_and_mutable_box_borrows() {
    trait Counter: Send + Sync {
        fn value(&self) -> i32;
        fn bump(&mut self);
    }
    struct LocalCounter(i32);
    impl Counter for LocalCounter {
        fn value(&self) -> i32 {
            self.0
        }
        fn bump(&mut self) {
            self.0 += 1;
        }
    }

    // Arc<dyn Trait + Send + Sync> stored with a base `dyn Trait` view works with both `get_arc_dyn` and `with_dyn`.
    let shared: std::sync::Arc<dyn Counter + Send + Sync> = std::sync::Arc::new(LocalCounter(7));
    let arc_handle = opaque::insert_arc_dyn_as::<dyn Counter + Send + Sync, dyn Counter>(
        shared,
        |value| value,
    );
    assert_eq!(
        opaque::with_dyn::<dyn Counter, i32>(arc_handle, |c| Ok(c.value())).ok(),
        Some(7)
    );
    let cloned = opaque::get_arc_dyn::<dyn Counter + Send + Sync>(arc_handle)
        .ok()
        .expect("get_arc_dyn");
    assert_eq!(cloned.value(), 7);
    assert!(opaque::with_mut_dyn::<dyn Counter, ()>(arc_handle, |_| Ok(())).is_err());
    assert_eq!(ferro_opaque_release(arc_handle), FERRO_OK);

    // Box<dyn Trait> supports mutable borrows through `with_mut_dyn`.
    let boxed: Box<dyn Counter> = Box::new(LocalCounter(10));
    let box_handle = opaque::insert_box_dyn::<dyn Counter>(boxed);
    assert!(opaque::with_mut_dyn::<dyn Counter, ()>(box_handle, |c| {
        c.bump();
        Ok(())
    })
    .is_ok());
    assert_eq!(
        opaque::with_dyn::<dyn Counter, i32>(box_handle, |c| Ok(c.value())).ok(),
        Some(11)
    );
    assert_eq!(ferro_opaque_release(box_handle), FERRO_OK);
}

#[test]
fn locked_framebuffer_buffer_and_generated_async_operation_end_to_end() {
    use ferroui_base::media::imaging::BitmapEncoderOptions;
    use ferroui_base::platform::{
        AlphaFormat, IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, PixelFormat,
        PixelFormats,
    };
    use ferroui_base::rendering::composition::frames::GpuCompletion;
    use ferroui_base::threading::Dispatcher;
    use ferroui_base::{PixelSize, Vector};
    use std::any::Any;
    use std::cell::RefCell;
    use std::io::Write;
    use std::rc::Rc;

    struct TestFb(Rc<RefCell<Vec<u8>>>);
    impl ILockedFramebuffer for TestFb {
        fn address(&self) -> *mut u8 {
            self.0.borrow_mut().as_mut_ptr()
        }
        fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            access(&mut self.0.borrow_mut());
        }
        fn size(&self) -> PixelSize {
            PixelSize::new(4, 2)
        }
        fn row_bytes(&self) -> i32 {
            16
        }
        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }
        fn format(&self) -> PixelFormat {
            PixelFormats::RGBA8888
        }
        fn alpha_format(&self) -> AlphaFormat {
            AlphaFormat::Premul
        }
        fn dispose(&self) {}
    }

    struct TestReadableBitmap(Rc<RefCell<Vec<u8>>>);
    impl IBitmapImpl for TestReadableBitmap {
        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }
        fn pixel_size(&self) -> PixelSize {
            PixelSize::new(4, 2)
        }
        fn version(&self) -> i32 {
            1
        }
        fn save(
            &self,
            _stream: &mut dyn Write,
            _options: &BitmapEncoderOptions,
        ) -> std::io::Result<()> {
            Ok(())
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IReadableBitmapImpl for TestReadableBitmap {
        fn format(&self) -> Option<PixelFormat> {
            Some(PixelFormats::RGBA8888)
        }
        fn alpha_format(&self) -> Option<AlphaFormat> {
            Some(AlphaFormat::Premul)
        }
        fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
            Rc::new(TestFb(self.0.clone()))
        }
    }

    // Run both UI-thread checks on one pinned UI thread so `ferro_init()` is only claimed once per process.
    std::thread::spawn(|| {
        let _scope = Dispatcher::unit_test_scope();
        assert_eq!(ferro_init(), FERRO_OK);

        // --- Part 1 (#2097): zero-copy FerroBuffer via `_buffer` and `ferro_framebuffer_buffer` ---
        let backing = Rc::new(RefCell::new(vec![0u8; 32]));
        let bmp_handle = opaque::insert_rc_dyn::<dyn IReadableBitmapImpl>(Rc::new(
            TestReadableBitmap(backing.clone()),
        ));

        let mut lock_handle: FerroHandle = 0;
        let mut buffer = FerroBuffer {
            layout: 0,
            format: 0,
            alpha: 0,
            width: 0,
            height: 0,
            stride: 0,
            data: std::ptr::null_mut(),
            length: 0,
            generation: 0,
        };
        assert_eq!(
            unsafe {
                ferro_i_readable_bitmap_impl_lock_buffer(bmp_handle, &mut lock_handle, &mut buffer)
            },
            FERRO_OK
        );
        assert_ne!(lock_handle, 0);
        assert_eq!(buffer.layout, 1);
        assert_eq!(buffer.format, 2); // FERRO_PIXEL_RGBA8888
        assert_eq!(buffer.alpha, 0); // FERRO_ALPHA_PREMUL
        assert_eq!(buffer.width, 4);
        assert_eq!(buffer.height, 2);
        assert_eq!(buffer.stride, 16);
        assert_eq!(buffer.length, 32);
        assert_eq!(buffer.generation, 1);
        assert!(!buffer.data.is_null());

        // Writing in place through the zero-copy pointer mutates the backing buffer directly.
        unsafe {
            let pixels = std::slice::from_raw_parts_mut(buffer.data, buffer.length as usize);
            pixels[0] = 0x11;
            pixels[1] = 0x22;
            pixels[2] = 0x33;
            pixels[3] = 0x44;
        }
        assert_eq!(&backing.borrow()[..4], &[0x11, 0x22, 0x33, 0x44]);

        let mut described = FerroBuffer {
            layout: 0,
            format: 0,
            alpha: 0,
            width: 0,
            height: 0,
            stride: 0,
            data: std::ptr::null_mut(),
            length: 0,
            generation: 0,
        };
        assert_eq!(
            unsafe { ferro_framebuffer_buffer(lock_handle, &mut described) },
            FERRO_OK
        );
        assert_eq!(described.data, buffer.data);
        assert_eq!(described.length, 32);
        let first_pixel = unsafe { std::slice::from_raw_parts(described.data, 4) };
        assert_eq!(first_pixel, [0x11, 0x22, 0x33, 0x44]);

        // Null output pointer and released handles fail closed.
        assert_eq!(
            unsafe { ferro_framebuffer_buffer(lock_handle, std::ptr::null_mut()) },
            FERRO_NULL_POINTER
        );
        assert_eq!(ferro_i_locked_framebuffer_dispose(lock_handle), FERRO_OK);
        assert_eq!(ferro_opaque_release(lock_handle), FERRO_OK);
        assert_eq!(
            unsafe { ferro_framebuffer_buffer(lock_handle, &mut described) },
            FERRO_BAD_HANDLE
        );
        assert_eq!(ferro_opaque_release(bmp_handle), FERRO_OK);

        // --- Part 2 (#2098): generated async operation completion & cancellation ---
        let completion = GpuCompletion::new();
        let handle = opaque::insert(completion);
        let mut op_id: i64 = 0;
        assert_eq!(
            unsafe { ferro_gpu_completion_wait(handle, &mut op_id) },
            FERRO_OK
        );
        assert!(op_id > 0);
        assert_eq!(ferro_operation_status(op_id), FERRO_PENDING);

        assert_eq!(ferro_gpu_completion_complete(handle), FERRO_OK);
        ferro_run_jobs();
        assert_eq!(ferro_operation_status(op_id), FERRO_OK);
        assert_eq!(ferro_operation_release(op_id), FERRO_OK);
        assert_eq!(ferro_opaque_release(handle), FERRO_OK);

        let pending = GpuCompletion::new();
        let pending_handle = opaque::insert(pending);
        let mut cancel_op: i64 = 0;
        assert_eq!(
            unsafe { ferro_gpu_completion_wait(pending_handle, &mut cancel_op) },
            FERRO_OK
        );
        assert_eq!(ferro_operation_status(cancel_op), FERRO_PENDING);
        assert_eq!(ferro_operation_cancel(cancel_op), FERRO_OK);
        assert_eq!(ferro_operation_status(cancel_op), FERRO_CANCELED);
        assert_eq!(ferro_operation_release(cancel_op), FERRO_OK);
        assert_eq!(ferro_opaque_release(pending_handle), FERRO_OK);
    })
    .join()
    .expect("ui-thread memory and async operation test thread");
}
