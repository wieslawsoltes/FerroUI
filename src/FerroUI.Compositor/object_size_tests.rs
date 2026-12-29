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

#[test]
#[cfg(target_pointer_width = "64")]
fn batch_and_render_data_structs_stay_within_size_ceilings() {
    use super::drawing::{
        CompositionRenderData, RenderDataResource, RenderDataStream, ServerCompositionRenderData,
    };
    use super::server::ServerDrawItem;
    use super::transport::BatchObject;
    use super::CompositionDrawItem;

    let comp_visual = size_of::<CompositionVisual>();
    let server_visual = size_of::<ServerCompositionVisual>();
    let draw_item = size_of::<CompositionDrawItem>();
    let server_draw_item = size_of::<ServerDrawItem>();
    let batch_object = size_of::<BatchObject>();
    let render_data_resource = size_of::<RenderDataResource>();
    let render_data_stream = size_of::<RenderDataStream>();
    let comp_render_data = size_of::<CompositionRenderData>();
    let server_render_data = size_of::<ServerCompositionRenderData>();
    let opaque_owner = size_of::<super::OpaqueOwnerSlot>();

    println!(
        "OBJECT_SIZES: CompositionVisual={comp_visual} (+16={}), ServerCompositionVisual={server_visual} (+16={}), \
         CompositionDrawItem={draw_item} (+16={}), ServerDrawItem={server_draw_item} (+16={}), \
         BatchObject={batch_object}, RenderDataResource={render_data_resource}, \
         RenderDataStream={render_data_stream}, CompositionRenderData={comp_render_data}, \
         ServerCompositionRenderData={server_render_data}, OpaqueOwnerSlot={opaque_owner}",
        comp_visual + RC_HEADER,
        server_visual + RC_HEADER,
        draw_item + RC_HEADER,
        server_draw_item + RC_HEADER,
    );

    assert_eq!(opaque_owner, 8, "OpaqueOwnerSlot must remain 8 bytes");
    assert!(batch_object <= 24, "BatchObject is {batch_object} bytes (ceiling 24)");
    assert!(
        render_data_resource <= 24,
        "RenderDataResource is {render_data_resource} bytes (ceiling 24)"
    );
    assert!(
        render_data_stream <= 112,
        "RenderDataStream is {render_data_stream} bytes (ceiling 112)"
    );
    assert!(
        comp_render_data <= 184,
        "CompositionRenderData is {comp_render_data} bytes (ceiling 184)"
    );
    assert!(
        server_render_data <= 256,
        "ServerCompositionRenderData is {server_render_data} bytes (ceiling 256)"
    );
}
