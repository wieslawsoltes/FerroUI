//! The sizes of the two objects every element of a tree has in the compositor.
//!
//! A tree of a few hundred thousand elements has as many visuals on the UI
//! thread and as many on the server, each in a block of its own, and an
//! allocator hands out blocks of fixed sizes: above a kilobyte the next sizes
//! are a quarter apart, so one field too many costs every visual a quarter of
//! its size. The sizes below are the ones the visuals fit in now
//! (desktop-performance.md, section 9.40); a field that is added to one of
//! them belongs in a box, behind an `Option`, if most visuals do not use it,
//! and a generated property that few visuals set belongs in `RARE_FIELDS` of
//! the generator, which keeps it in a second block.

use super::server::ServerCompositionVisual;
use super::visual::CompositionVisual;
use std::mem::size_of;

/// What an `Rc` keeps in front of its value: the two counts.
const RC_HEADER: usize = 2 * size_of::<usize>();

#[test]
#[cfg(target_pointer_width = "64")]
fn a_visual_of_the_ui_thread_fits_a_block_of_512_bytes() {
    assert!(
        size_of::<CompositionVisual>() + RC_HEADER <= 512,
        "CompositionVisual is {} bytes",
        size_of::<CompositionVisual>()
    );
}

#[test]
#[cfg(target_pointer_width = "64")]
fn a_visual_of_the_server_fits_a_block_of_640_bytes() {
    assert!(
        size_of::<ServerCompositionVisual>() + RC_HEADER <= 640,
        "ServerCompositionVisual is {} bytes",
        size_of::<ServerCompositionVisual>()
    );
}

/// What a visual that only draws has instead of the two visuals: an item on each thread
/// (desktop-performance.md, section 9.42).
#[test]
#[cfg(target_pointer_width = "64")]
fn a_drawing_item_fits_a_block_of_80_bytes_and_its_server_item_one_of_128() {
    use super::server::ServerDrawItem;
    use super::CompositionDrawItem;
    assert!(
        size_of::<CompositionDrawItem>() + RC_HEADER <= 80,
        "CompositionDrawItem is {} bytes",
        size_of::<CompositionDrawItem>()
    );
    // The count of the feature is a word more.
    let counted = if cfg!(feature = "perf-counters") { 8 } else { 0 };
    assert!(
        size_of::<ServerDrawItem>() + RC_HEADER <= 128 + counted,
        "ServerDrawItem is {} bytes",
        size_of::<ServerDrawItem>()
    );
}
