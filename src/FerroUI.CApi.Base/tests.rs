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
