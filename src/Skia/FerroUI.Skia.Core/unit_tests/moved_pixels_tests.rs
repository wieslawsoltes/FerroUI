//! What a scroll moves in a layer in memory (`move_pixels_by_copy`).

use super::moved_scenes::{check_moved_pixels, sized};
use crate::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};

#[test]
fn moved_pixels_of_a_layer_in_memory_are_the_bytes_that_were_there() {
    check_moved_pixels(&SurfaceRenderTarget::new(sized(SurfaceRenderTargetCreateInfo::default())));
}
