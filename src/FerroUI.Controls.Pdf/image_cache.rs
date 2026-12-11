//! The images of a document, one bitmap of the render backend per decoded image (#1758).
//!
//! The scene of a page draws an image object through the bitmap pipeline, which uploads a bitmap
//! to the GPU of the render backend once and draws that texture for as long as the bitmap lives.
//! An image used on many pages, drawn twice on one page, or met again after the scene cache
//! dropped its page would otherwise become a new bitmap and a new upload each time. The document
//! therefore keeps its images here: keyed by their decoded pixels (with the soft mask and the fill
//! colour of a stencil mask, everything that changes what is drawn), counted in bytes by a budget
//! of the media frame contracts (`FrameBudget`), and dropped least recently used first when the
//! budget is full. A scene that still draws a dropped image keeps its bitmap; the cache only stops
//! handing it out.
//!
//! PDFium's public API names no object number for an image object, so the key is a 128-bit hash
//! of what PDFium decoded, the same for every placement of one image XObject and for identical
//! images of different objects. Decoding stays with PDFium.

use ferroui_base::rendering::composition::frames::{
    FrameAlpha, FrameBudget, FrameBudgetLimits, FrameColor, FrameError, FrameFormat, FrameIdentity,
    FrameMetadata, FramePlane, FrameRegion, FrameReservation, FrameRotation,
};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The bytes the images of a document may keep: the byte limit of the media frames
/// (`FrameBudgetLimits::default().bytes`, 128 MiB).
pub(crate) const IMAGE_CACHE_BUDGET: u64 = 128 * 1024 * 1024;
/// The most images the budget admits, whatever their bytes.
const MAX_IMAGES: u64 = 4096;
/// The largest side of an image the budget admits.
const MAX_DIMENSION: u32 = 65_535;

/// What identifies a decoded image: its size and two independent hashes of what was decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ImageKey {
    pub width: u32,
    pub height: u32,
    hash: (u64, u64),
}

/// Builds an [`ImageKey`] from the parts of a decoded image, in order.
pub(crate) struct ImageKeyBuilder {
    width: u32,
    height: u32,
    first: DefaultHasher,
    second: DefaultHasher,
}

impl ImageKeyBuilder {
    /// A key of an image of `width` x `height` pixels.
    pub(crate) fn new(width: u32, height: u32) -> Self {
        let mut first = DefaultHasher::new();
        let mut second = DefaultHasher::new();
        // The two hashers differ from their first byte: two functions of the same input.
        first.write_u8(0x1F);
        second.write_u8(0xE7);
        let mut builder = Self { width, height, first, second };
        builder.write_u64(u64::from(width));
        builder.write_u64(u64::from(height));
        builder
    }

    /// A number: a format, a size, a colour.
    pub(crate) fn write_u64(&mut self, value: u64) {
        self.first.write_u64(value);
        self.second.write_u64(value);
    }

    /// Bytes, with their length.
    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_u64(bytes.len() as u64);
        self.first.write(bytes);
        self.second.write(bytes);
    }

    pub(crate) fn finish(self) -> ImageKey {
        ImageKey { width: self.width, height: self.height, hash: (self.first.finish(), self.second.finish()) }
    }
}

struct Entry<T> {
    value: T,
    last_used: u64,
    /// The bytes of the image in the budget, given back when the entry is dropped.
    _reservation: FrameReservation,
}

/// The images of a document by their key. `T` is the bitmap (`Rc<Bitmap>`); the tests use other
/// values.
pub(crate) struct ImageCache<T: Clone> {
    budget: FrameBudget,
    source: u64,
    sequence: u64,
    clock: u64,
    entries: HashMap<ImageKey, Entry<T>>,
    /// How many images were made (and so uploaded when drawn), and how many were handed out again.
    created: u64,
    reused: u64,
}

impl<T: Clone> ImageCache<T> {
    /// A cache of at most `bytes` of images.
    pub(crate) fn new(bytes: u64) -> Self {
        static SOURCES: AtomicU64 = AtomicU64::new(1);
        let limits =
            FrameBudgetLimits { frames: MAX_IMAGES, bytes, max_dimension: MAX_DIMENSION, ..FrameBudgetLimits::default() };
        Self {
            budget: FrameBudget::new(limits),
            source: SOURCES.fetch_add(1, Ordering::Relaxed),
            sequence: 0,
            clock: 0,
            entries: HashMap::new(),
            created: 0,
            reused: 0,
        }
    }

    /// The image of `key`: the one made before, or the one `create` makes now, kept when it fits
    /// the budget (the least recently used images make room for it).
    pub(crate) fn get_or_create(&mut self, key: ImageKey, create: impl FnOnce() -> T) -> T {
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = self.clock;
            self.reused += 1;
            return entry.value.clone();
        }
        let value = create();
        self.created += 1;
        let Some(metadata) = self.metadata(&key) else { return value };
        let reservation = loop {
            match self.budget.reserve(metadata.clone()) {
                Ok(reservation) => break Some(reservation),
                Err(FrameError::BudgetExceeded) if self.evict_least_recently_used() => {}
                Err(_) => break None,
            }
        };
        if let Some(reservation) = reservation {
            self.entries.insert(key, Entry { value: value.clone(), last_used: self.clock, _reservation: reservation });
        }
        value
    }

    /// How many images were made since the cache was.
    #[cfg(test)]
    pub(crate) fn created(&self) -> u64 {
        self.created
    }

    /// How many times an image was handed out again instead of made.
    #[cfg(test)]
    pub(crate) fn reused(&self) -> u64 {
        self.reused
    }

    /// The images kept and their bytes.
    #[cfg(test)]
    pub(crate) fn usage(&self) -> ferroui_base::rendering::composition::frames::FrameBudgetUsage {
        self.budget.usage()
    }

    /// Drops every image.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    fn evict_least_recently_used(&mut self) -> bool {
        let victim = self.entries.iter().min_by_key(|(_, entry)| entry.last_used).map(|(key, _)| *key);
        victim.is_some_and(|key| self.entries.remove(&key).is_some())
    }

    /// The description of an image for the budget: premultiplied BGRA, four bytes a pixel.
    fn metadata(&mut self, key: &ImageKey) -> Option<FrameMetadata> {
        if key.width == 0 || key.height == 0 {
            return None;
        }
        self.sequence += 1;
        let stride = u64::from(key.width) * 4;
        let bytes = stride * u64::from(key.height);
        Some(FrameMetadata {
            identity: FrameIdentity { source: self.source, generation: 0, sequence: self.sequence },
            width: key.width,
            height: key.height,
            visible: FrameRegion { x: 0, y: 0, width: key.width, height: key.height },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 0,
            planes: vec![FramePlane { offset: 0, stride, length: bytes }],
            retained_bytes: bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::rendering::composition::frames::FrameBudgetUsage;
    use std::rc::Rc;

    fn key(width: u32, height: u32, pixels: &[u8]) -> ImageKey {
        let mut builder = ImageKeyBuilder::new(width, height);
        builder.write_bytes(pixels);
        builder.finish()
    }

    #[test]
    fn the_budget_is_the_byte_limit_of_the_media_frames() {
        assert_eq!(FrameBudgetLimits::default().bytes, IMAGE_CACHE_BUDGET);
    }

    #[test]
    fn an_image_used_again_is_made_once() {
        let mut cache: ImageCache<Rc<u32>> = ImageCache::new(IMAGE_CACHE_BUDGET);
        let first = cache.get_or_create(key(4, 4, &[1; 64]), || Rc::new(1));
        let again = cache.get_or_create(key(4, 4, &[1; 64]), || Rc::new(2));
        assert!(Rc::ptr_eq(&first, &again));
        assert_eq!(1, cache.created());
        assert_eq!(1, cache.reused());
        assert_eq!(FrameBudgetUsage { frames: 1, bytes: 4 * 4 * 4 }, cache.usage());
    }

    #[test]
    fn images_whose_pixels_or_size_differ_are_different_images() {
        assert_ne!(key(4, 4, &[1; 64]), key(4, 4, &[2; 64]));
        assert_ne!(key(4, 4, &[1; 64]), key(8, 2, &[1; 64]));
        let mut with_colour = ImageKeyBuilder::new(4, 4);
        with_colour.write_bytes(&[1; 64]);
        with_colour.write_u64(0xFF00_8000);
        assert_ne!(key(4, 4, &[1; 64]), with_colour.finish());
    }

    #[test]
    fn the_least_recently_used_image_makes_room() {
        // Room for two images of 4 x 4 pixels.
        let mut cache: ImageCache<Rc<u32>> = ImageCache::new(2 * 4 * 4 * 4);
        let (a, b, c) = (key(4, 4, &[1; 64]), key(4, 4, &[2; 64]), key(4, 4, &[3; 64]));
        cache.get_or_create(a, || Rc::new(1));
        cache.get_or_create(b, || Rc::new(2));
        // `a` is used again, so `b` is the least recently used when `c` comes.
        cache.get_or_create(a, || Rc::new(9));
        cache.get_or_create(c, || Rc::new(3));
        assert_eq!(3, cache.created());
        assert_eq!(1, *cache.get_or_create(a, || Rc::new(9)));
        assert_eq!(20, *cache.get_or_create(b, || Rc::new(20)), "b was dropped and made again");
        assert_eq!(4, cache.created());
        assert_eq!(2, cache.usage().frames);
    }

    #[test]
    fn an_image_larger_than_the_budget_is_drawn_but_not_kept() {
        let mut cache: ImageCache<Rc<u32>> = ImageCache::new(16);
        assert_eq!(7, *cache.get_or_create(key(4, 4, &[1; 64]), || Rc::new(7)));
        assert_eq!(FrameBudgetUsage::default(), cache.usage());
        cache.get_or_create(key(4, 4, &[1; 64]), || Rc::new(8));
        assert_eq!(2, cache.created());
    }

    #[test]
    fn cleared_the_cache_gives_its_bytes_back() {
        let mut cache: ImageCache<Rc<u32>> = ImageCache::new(IMAGE_CACHE_BUDGET);
        cache.get_or_create(key(4, 4, &[1; 64]), || Rc::new(1));
        cache.clear();
        assert_eq!(FrameBudgetUsage::default(), cache.usage());
    }
}
