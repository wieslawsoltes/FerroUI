//! What .NET reads of a text at once: where it breaks.

use crate::managed_media::{give, slice};
use ferroui_base::media::text_formatting::unicode::{GraphemeEnumerator, LineBreakEnumerator, SentenceBreakEnumerator, WordBreakEnumerator};
use ferroui_capi::FerroStatus;
use ferroui_capi_base::FerroSlice;

/// The parts of a text as numbers, which are the caller's (`ferro_slice_release`). `kind` is 0 for graphemes (the first code point, the place and the length of each), 1 for words
/// (the place and the length in units, then in code points), 2 for sentences (the place and the length) and 3 for the places a line may
/// break (where it is measured to, where the next one begins, and 1 where it must break).
///
/// # Safety
/// `text` has `length` units, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_text_breaks(text: *const u16, length: i64, kind: i32, out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    let text = unsafe { slice(text, length) };
    let mut parts: Vec<i32> = Vec::new();
    let mut add = |values: &[usize]| parts.extend(values.iter().map(|value| *value as i32));
    match kind {
        0 => {
            let mut graphemes = GraphemeEnumerator::new(text);
            while let Some(part) = graphemes.move_next() {
                add(&[part.first_codepoint().value() as usize, part.offset(), part.length()]);
            }
        }
        1 => {
            let mut words = WordBreakEnumerator::new(text);
            while let Some(part) = words.move_next() {
                add(&[part.offset(), part.length(), part.codepoint_offset(), part.codepoint_length()]);
            }
        }
        2 => {
            let mut sentences = SentenceBreakEnumerator::new(text);
            while let Some(part) = sentences.move_next() {
                add(&[part.offset(), part.text().len()]);
            }
        }
        _ => {
            let mut breaks = LineBreakEnumerator::new(text);
            while let Some(part) = breaks.move_next() {
                add(&[part.position_measure(), part.position_wrap(), usize::from(part.required())]);
            }
        }
    }
    // SAFETY: the caller's.
    unsafe { give(parts, out) }
}
