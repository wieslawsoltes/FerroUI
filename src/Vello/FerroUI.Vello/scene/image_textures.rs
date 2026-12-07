//! What the sinks over a GPU keep of the textures of images between frames.
//!
//! The pixels of an image are uploaded to a texture when the image is first
//! drawn. A texture that a render did not draw is kept for a while: content
//! that scrolls out of view and back, or is drawn now and then, is not
//! uploaded again, which on a phone in a browser is the slow part of a frame
//! that reveals images (a copy of the pixels in the module, and the upload).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// The renders a texture that is no longer drawn is always kept for.
pub(crate) const IMAGE_TEXTURE_LIFETIME: u64 = 16;

/// The renders a texture that is no longer drawn is kept for at most, while
/// the textures fit [`IMAGE_TEXTURE_BUDGET`].
pub(crate) const IMAGE_TEXTURE_IDLE_LIFETIME: u64 = 3600;

/// The default of the bytes of the textures of images the renders keep beyond those they drew in
/// the last [`IMAGE_TEXTURE_LIFETIME`] renders: those drawn the longest ago are released first.
pub(crate) const IMAGE_TEXTURE_BUDGET: u64 = 128 * 1024 * 1024;

/// The budget in use: `VelloOptions::max_image_texture_bytes` of the render interface last made
/// (#1910). The sinks of every window share it.
static IMAGE_TEXTURE_BUDGET_BYTES: AtomicU64 = AtomicU64::new(IMAGE_TEXTURE_BUDGET);

/// Sets the budget of the textures of images (`VelloOptions::max_image_texture_bytes`).
pub(crate) fn set_image_texture_budget(bytes: u64) {
    IMAGE_TEXTURE_BUDGET_BYTES.store(bytes, Ordering::Relaxed);
}

/// The budget of the textures of images in use.
pub(crate) fn image_texture_budget() -> u64 {
    IMAGE_TEXTURE_BUDGET_BYTES.load(Ordering::Relaxed)
}

/// The bytes of a texture of RGBA pixels of 8 bits a channel.
pub(crate) fn rgba_bytes(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height) * 4
}

/// Releases the textures of `textures` that render `render_count` does not
/// keep, within the budget in use ([`image_texture_budget`]); see
/// [`release_unused_textures_within`].
pub(crate) fn release_unused_textures<T>(
    textures: &mut HashMap<u64, T>,
    render_count: u64,
    usage: impl Fn(&T) -> (u64, u64),
    release: impl FnMut(T),
) {
    release_unused_textures_within(textures, render_count, image_texture_budget(), usage, release)
}

/// Releases the textures of `textures` that render `render_count` does not
/// keep: one drawn in the last [`IMAGE_TEXTURE_LIFETIME`] renders is kept;
/// one drawn before is kept while it was drawn in the last
/// [`IMAGE_TEXTURE_IDLE_LIFETIME`] renders and all the textures, the older
/// ones released first, fit `budget` bytes. `usage` gives the
/// render a texture was last drawn in and its bytes; `release` takes each
/// texture that is not kept.
pub(crate) fn release_unused_textures_within<T>(
    textures: &mut HashMap<u64, T>,
    render_count: u64,
    budget: u64,
    usage: impl Fn(&T) -> (u64, u64),
    mut release: impl FnMut(T),
) {
    let mut total = 0;
    let mut idle = Vec::new();
    for (id, texture) in textures.iter() {
        let (last_used, bytes) = usage(texture);
        total += bytes;
        if render_count - last_used >= IMAGE_TEXTURE_LIFETIME {
            idle.push((last_used, bytes, *id));
        }
    }
    idle.sort_unstable();

    for (last_used, bytes, id) in idle {
        if total <= budget && render_count - last_used < IMAGE_TEXTURE_IDLE_LIFETIME {
            break;
        }
        if let Some(texture) = textures.remove(&id) {
            total -= bytes;
            release(texture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(textures: &mut HashMap<u64, (u64, u64)>, render_count: u64) -> Vec<u64> {
        let mut released = Vec::new();
        let ids: HashMap<(u64, u64), u64> = textures.iter().map(|(id, usage)| (*usage, *id)).collect();
        release_unused_textures_within(textures, render_count, IMAGE_TEXTURE_BUDGET, |usage| *usage, |usage| released.push(ids[&usage]));
        released.sort_unstable();
        released
    }

    #[test]
    fn a_texture_that_left_the_scene_is_kept_while_the_textures_fit_the_budget() {
        let mut textures = HashMap::from([(1, (10, 5_000_000)), (2, (100, 5_000_000))]);
        assert!(release(&mut textures, 100).is_empty());
        assert_eq!(textures.len(), 2);
    }

    #[test]
    fn the_textures_drawn_the_longest_ago_are_released_first_beyond_the_budget() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([(1, (10, 60 * mb)), (2, (20, 60 * mb)), (3, (30, 60 * mb))]);
        assert_eq!(release(&mut textures, 100), vec![1]);
        assert_eq!(textures.len(), 2);
    }

    #[test]
    fn a_texture_drawn_in_the_last_renders_is_kept_beyond_the_budget() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([(1, (95, 100 * mb)), (2, (99, 100 * mb))]);
        assert!(release(&mut textures, 100).is_empty());
    }

    #[test]
    fn a_texture_not_drawn_for_long_is_released_within_the_budget() {
        let mut textures = HashMap::from([(1, (1, 1000)), (2, (IMAGE_TEXTURE_IDLE_LIFETIME, 1000))]);
        assert_eq!(release(&mut textures, IMAGE_TEXTURE_IDLE_LIFETIME + 1), vec![1]);
    }

    #[test]
    fn the_budget_of_the_options_bounds_the_textures_kept() {
        // #1910: the default is the budget of before, and a smaller one releases more.
        assert_eq!(crate::VelloOptions::default().max_image_texture_bytes, IMAGE_TEXTURE_BUDGET);
        let mut textures = HashMap::from([(1, (10, 1000)), (2, (20, 1000)), (3, (30, 1000))]);
        let mut released = Vec::new();
        release_unused_textures_within(&mut textures, 100, 1500, |usage| *usage, |usage| released.push(usage.0));
        released.sort_unstable();
        assert_eq!(released, vec![10, 20]);
        assert_eq!(textures.len(), 1);
    }
}
