//! The shared cache of decoded images (#1907) under a scrolling list: each operation scrolls a list
//! of 20 visible rows by 20 rows over 400 distinct thumbnails, asking the cache for the thumbnail of
//! each row that comes into view and adding a newly made one when the cache does not have it. The
//! budget holds 64 thumbnails, so the cache evicts all the time; the rows that scroll out drop their
//! thumbnails. The gate keeps the cost of the lookups and of the eviction, and the smoke test checks
//! that the budget is respected.

use crate::harness::Registry;
use ferroui_base::media::imaging::{Bitmap, ImageCache, ImageCacheKey};
use ferroui_base::platform::{AlphaFormat, IPlatformRenderInterface, PixelFormats};
use ferroui_base::rendering::testing::{DrawingLog, MockPlatformRenderInterface};
use ferroui_base::{FerroLocator, PixelSize, Vector};
use std::collections::VecDeque;
use std::rc::Rc;

const THUMBNAIL: i32 = 16;
const THUMBNAIL_BYTES: usize = (THUMBNAIL * THUMBNAIL * 4) as usize;
const DISTINCT: usize = 400;
const VISIBLE: usize = 20;
const BUDGET_ENTRIES: usize = 64;

pub struct ImageCacheScrolling {
    keys: Vec<ImageCacheKey>,
    pixels: Vec<u8>,
    visible: VecDeque<Rc<Bitmap>>,
    top: usize,
}

impl ImageCacheScrolling {
    pub fn new() -> Self {
        let render: Rc<dyn IPlatformRenderInterface> = MockPlatformRenderInterface::new(DrawingLog::new());
        FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(render);
        ImageCache::set_enabled(true);
        ImageCache::clear();
        ImageCache::set_max_entries(BUDGET_ENTRIES * 2);
        ImageCache::set_budget_bytes(BUDGET_ENTRIES * THUMBNAIL_BYTES);
        let keys = (0..DISTINCT).map(|index| ImageCacheKey::new(&format!("https://example.com/{index}.jpg"), 0, 0)).collect();
        Self { keys, pixels: vec![0x80; THUMBNAIL_BYTES], visible: VecDeque::with_capacity(VISIBLE), top: 0 }
    }

    fn thumbnail(&self) -> Rc<Bitmap> {
        Rc::new(Bitmap::from_pixels(
            PixelFormats::RGBA8888,
            AlphaFormat::Premul,
            &self.pixels,
            PixelSize::new(THUMBNAIL, THUMBNAIL),
            Vector::new(96.0, 96.0),
            THUMBNAIL * 4,
        ))
    }

    /// Scrolls by one screen of rows.
    pub fn scroll(&mut self) -> usize {
        for _ in 0..VISIBLE {
            let index = (self.top + VISIBLE) % DISTINCT;
            let key = &self.keys[index];
            let bitmap = match ImageCache::get(key) {
                Some(bitmap) => bitmap,
                None => ImageCache::insert(key.clone(), self.thumbnail()),
            };
            if self.visible.len() == VISIBLE {
                self.visible.pop_front();
            }
            self.visible.push_back(bitmap);
            self.top = (self.top + 1) % DISTINCT;
        }
        ImageCache::statistics().used_bytes
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("rendering", "ImageCacheScrolling");
    class.benchmark("scroll", "", ImageCacheScrolling::new, |b| b.scroll());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_cache_scrolling() {
        crate::harness::smoke_class(super::register, "ImageCacheScrolling");
    }

    #[test]
    fn scrolling_keeps_the_cache_in_its_budget() {
        let scope = FerroLocator::enter_scope();
        let mut list = ImageCacheScrolling::new();
        for _ in 0..(DISTINCT / VISIBLE) * 3 {
            let used = list.scroll();
            assert!(used <= ImageCache::budget_bytes(), "{used} bytes over the budget");
        }
        let statistics = ImageCache::statistics();
        assert!(statistics.evictions > 0);
        assert!(statistics.entry_count <= BUDGET_ENTRIES);
        // The visible rows are shared, whether the cache keeps them or not.
        assert!(statistics.entry_count + statistics.weak_entry_count >= VISIBLE.min(BUDGET_ENTRIES));
        drop(list);
        scope.dispose();
    }
}
