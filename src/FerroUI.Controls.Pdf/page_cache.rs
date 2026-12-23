//! The GPU page textures of a [`PdfPagesPresenter`](crate::PdfPagesPresenter): which pages are drawn
//! from textures, cut into which tiles, within which budget (docs/pdf.md, section 4).
//!
//! A page whose scene is heavy is drawn by tile visuals with a bitmap cache: the compositor renders
//! each tile once into an off-screen render target of the render backend (a GPU texture on every
//! GPU backend) and draws that texture in every later frame, so scrolling and a zoom gesture move
//! and scale textures instead of replaying the page's drawing commands. Nothing here rasterizes or
//! allocates a texture: this module decides which tiles exist and accounts their bytes with the
//! budget of the media frame contracts (`FrameBudget`), whose reservations a tile holds for as long
//! as its visual exists.
//!
//! The decisions are plain values so that the tests check them without a GPU or a PDFium.

use ferroui_base::rendering::composition::frames::{
    FrameAlpha, FrameBudget, FrameBudgetLimits, FrameBudgetUsage, FrameColor, FrameError, FrameFormat, FrameIdentity,
    FrameMetadata, FramePlane, FrameRegion, FrameReservation, FrameRotation,
};
use ferroui_base::{PixelSize, Rect, Size};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The default budget of the page textures in bytes: the byte limit of the media frame budget
/// (`FrameBudgetLimits::default().bytes`, 128 MiB).
pub const DEFAULT_PAGE_CACHE_BUDGET: u64 = 128 * 1024 * 1024;
/// A page whose texture is at most this many device pixels on both sides is one tile.
pub(crate) const SINGLE_TILE_PIXELS: i64 = 4096;
/// The side of a tile of a larger page, in device pixels.
pub(crate) const TILE_PIXELS: i64 = 2048;
/// The pages with fewer drawing commands than this are drawn from their commands: replaying them
/// costs less than the memory of a texture. The gate benchmark of the page cache tunes it.
pub(crate) const MIN_CACHED_NODES: usize = 128;
/// How long the zoom must stay unchanged before the pages are drawn again at the new zoom; until
/// then the textures of the former zoom are scaled.
pub(crate) const ZOOM_REST: Duration = Duration::from_millis(200);
/// Textures drawn at one zoom are kept for another within this distance of their base-2
/// logarithms (a quarter of a percent): a layout that moves the zoom by a rounding error does
/// not draw the pages again.
const ZOOM_TOLERANCE: f64 = 1.0 / 256.0;
/// The most tiles the budget admits, whatever their bytes.
const MAX_TILES: u64 = 4096;
/// The largest side of a tile the budget admits (a tile is at most `SINGLE_TILE_PIXELS`).
const MAX_DIMENSION: u32 = 16384;

/// Whether textures drawn at zoom `drawn` are kept for zoom `zoom`.
pub(crate) fn same_zoom(drawn: f64, zoom: f64) -> bool {
    drawn > 0.0 && zoom > 0.0 && (zoom / drawn).log2().abs() <= ZOOM_TOLERANCE
}

/// A tile of a page, by its column and row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TileId {
    pub column: u32,
    pub row: u32,
}

/// A tile: its place in the page and the size of its texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tile {
    pub id: TileId,
    /// In device-independent pixels from the page's top left corner, at the zoom the page is
    /// drawn at.
    pub rect: Rect,
    /// The size of its texture in device pixels.
    pub pixels: PixelSize,
}

impl Tile {
    fn same(&self, other: &Tile) -> bool {
        self.id == other.id && self.pixels == other.pixels
    }

    /// The bytes of its texture: four a pixel.
    pub(crate) fn bytes(&self) -> u64 {
        self.pixels.width.max(0) as u64 * self.pixels.height.max(0) as u64 * 4
    }
}

/// The tiles of a page of `size` (device-independent pixels at the zoom it is drawn at) at
/// `scaling` device pixels per device-independent pixel that intersect `window` (in the same
/// coordinates as the tiles). A page of at most [`SINGLE_TILE_PIXELS`] on both sides is one tile;
/// a larger one is cut into tiles of [`TILE_PIXELS`], and only those in the window are listed.
pub(crate) fn tile_grid(size: Size, scaling: f64, window: Rect) -> Vec<Tile> {
    let valid = |value: f64| value.is_finite() && value > 0.0;
    if !valid(size.width) || !valid(size.height) || !valid(scaling) || !window.width.is_finite() || !window.height.is_finite()
    {
        return Vec::new();
    }
    let width = (size.width * scaling).ceil() as i64;
    let height = (size.height * scaling).ceil() as i64;
    if width <= 0 || height <= 0 {
        return Vec::new();
    }
    let single = width <= SINGLE_TILE_PIXELS && height <= SINGLE_TILE_PIXELS;
    let step = if single { width.max(height) } else { TILE_PIXELS };
    let columns = (width + step - 1) / step;
    let rows = (height + step - 1) / step;
    // The columns and rows the window covers, in device pixels of the page.
    let range = |start: f64, length: f64, count: i64| {
        let first = ((start * scaling) / step as f64).floor().max(0.0) as i64;
        let last = (((start + length) * scaling) / step as f64).ceil().min(count as f64) as i64;
        first.min(count)..last.max(first.min(count))
    };
    let mut tiles = Vec::new();
    for row in range(window.y, window.height, rows) {
        for column in range(window.x, window.width, columns) {
            let (x0, y0) = (column * step, row * step);
            let (x1, y1) = ((x0 + step).min(width), (y0 + step).min(height));
            let rect = Rect::new(
                x0 as f64 / scaling,
                y0 as f64 / scaling,
                (x1 - x0) as f64 / scaling,
                (y1 - y0) as f64 / scaling,
            );
            if !intersects(rect, window) {
                continue;
            }
            tiles.push(Tile {
                id: TileId { column: column as u32, row: row as u32 },
                rect,
                pixels: PixelSize::new((x1 - x0) as i32, (y1 - y0) as i32),
            });
        }
    }
    tiles
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// The vertical distance between a page and the viewport, 0 for a page in it: the order in which
/// pages get textures and the reverse of the order in which they give them back.
pub(crate) fn distance_to(page: Rect, viewport: Rect) -> f64 {
    if page.y + page.height < viewport.y {
        viewport.y - (page.y + page.height)
    } else if page.y > viewport.y + viewport.height {
        page.y - (viewport.y + viewport.height)
    } else {
        0.0
    }
}

/// What a page asks of the cache in a layout pass.
#[derive(Clone, Debug)]
pub(crate) struct PageRequest {
    pub page: usize,
    /// The zoom its textures are drawn at.
    pub zoom: f64,
    /// Device pixels per device-independent pixel.
    pub scaling: f64,
    /// From the viewport (`distance_to`).
    pub distance: f64,
    /// The tiles it needs, all or none.
    pub tiles: Vec<Tile>,
}

struct CachedTile {
    tile: Tile,
    /// The bytes of the tile's texture in the budget, given back when the tile is dropped.
    _reservation: FrameReservation,
}

struct CachedPage {
    zoom: f64,
    scaling: f64,
    distance: f64,
    last_used: u64,
    tiles: Vec<CachedTile>,
}

/// The pages drawn from textures and the reservations of their tiles in the budget.
pub(crate) struct PageTextureCache {
    budget: FrameBudget,
    source: u64,
    sequence: u64,
    clock: u64,
    pages: BTreeMap<usize, CachedPage>,
}

impl PageTextureCache {
    /// A cache of at most `bytes` of textures.
    pub(crate) fn new(bytes: u64) -> Self {
        static SOURCES: AtomicU64 = AtomicU64::new(1);
        let limits =
            FrameBudgetLimits { frames: MAX_TILES, bytes, max_dimension: MAX_DIMENSION, ..FrameBudgetLimits::default() };
        Self {
            budget: FrameBudget::new(limits),
            source: SOURCES.fetch_add(1, Ordering::Relaxed),
            sequence: 0,
            clock: 0,
            pages: BTreeMap::new(),
        }
    }

    /// The tiles and bytes held now.
    pub(crate) fn usage(&self) -> FrameBudgetUsage {
        self.budget.usage()
    }

    /// Gives every texture back.
    pub(crate) fn clear(&mut self) {
        self.pages.clear();
    }

    /// The zoom a page's textures are drawn at and its tiles, for a page drawn from textures.
    pub(crate) fn page(&self, page: usize) -> Option<(f64, Vec<Tile>)> {
        self.pages.get(&page).map(|entry| (entry.zoom, entry.tiles.iter().map(|cached| cached.tile).collect()))
    }

    /// Takes the requests of a layout pass: the pages asked for get their tiles nearest first while
    /// the budget lasts, a farther page giving its textures back to a nearer one (the least recently
    /// used first among pages as far); a page whose tiles do not all fit is drawn from its commands.
    /// Pages not asked for give their textures back. Returns the pages drawn from textures.
    pub(crate) fn update(&mut self, mut requests: Vec<PageRequest>) -> Vec<usize> {
        self.clock += 1;
        let asked: BTreeSet<usize> = requests.iter().map(|request| request.page).collect();
        self.pages.retain(|page, _| asked.contains(page));
        requests.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.page.cmp(&b.page)));
        // A page drawn at another zoom or scaling gives its textures back, and every page the tiles
        // that left its window, before any page reserves more.
        for request in &requests {
            let Some(entry) = self.pages.get_mut(&request.page) else { continue };
            if !same_zoom(entry.zoom, request.zoom) || entry.scaling != request.scaling {
                self.pages.remove(&request.page);
                continue;
            }
            entry.tiles.retain(|cached| request.tiles.iter().any(|tile| tile.same(&cached.tile)));
            entry.distance = request.distance;
        }
        let mut granted = Vec::new();
        for request in &requests {
            if !request.tiles.is_empty() && self.admit(request) {
                granted.push(request.page);
            } else {
                self.pages.remove(&request.page);
            }
        }
        granted.sort_unstable();
        granted
    }

    /// Reserves the tiles of a page it does not hold yet; on failure the page holds none.
    fn admit(&mut self, request: &PageRequest) -> bool {
        let mut entry = self.pages.remove(&request.page).unwrap_or(CachedPage {
            zoom: request.zoom,
            scaling: request.scaling,
            distance: request.distance,
            last_used: self.clock,
            tiles: Vec::new(),
        });
        for tile in &request.tiles {
            if entry.tiles.iter().any(|cached| cached.tile.same(tile)) {
                continue;
            }
            let reservation = loop {
                // Each attempt describes the texture again (a new sequence number); the description
                // is made before the budget is borrowed.
                let metadata = self.metadata(tile);
                match self.budget.reserve(metadata) {
                    Ok(reservation) => break Some(reservation),
                    Err(FrameError::BudgetExceeded) if self.evict_farther_than(request.distance) => {}
                    Err(_) => break None,
                }
            };
            match reservation {
                Some(reservation) => entry.tiles.push(CachedTile { tile: *tile, _reservation: reservation }),
                // Dropping the entry gives back what it reserved.
                None => return false,
            }
        }
        // The tiles in the order of the request.
        entry.tiles.sort_by_key(|cached| request.tiles.iter().position(|tile| tile.same(&cached.tile)));
        entry.distance = request.distance;
        entry.last_used = self.clock;
        self.pages.insert(request.page, entry);
        true
    }

    /// Drops the textures of the page farthest from the viewport and farther than `distance` (the
    /// least recently used of those as far). Returns whether one was dropped.
    fn evict_farther_than(&mut self, distance: f64) -> bool {
        let victim = self
            .pages
            .iter()
            .filter(|(_, entry)| entry.distance > distance)
            .max_by(|(_, a), (_, b)| a.distance.total_cmp(&b.distance).then(b.last_used.cmp(&a.last_used)))
            .map(|(page, _)| *page);
        match victim {
            Some(page) => {
                self.pages.remove(&page);
                true
            }
            None => false,
        }
    }

    /// The description of a tile's texture for the budget: premultiplied BGRA, four bytes a pixel.
    fn metadata(&mut self, tile: &Tile) -> FrameMetadata {
        self.sequence += 1;
        let width = tile.pixels.width.max(0) as u32;
        let height = tile.pixels.height.max(0) as u32;
        let stride = u64::from(width) * 4;
        let bytes = tile.bytes();
        FrameMetadata {
            identity: FrameIdentity { source: self.source, generation: 0, sequence: self.sequence },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(page: usize, distance: f64, size: Size) -> PageRequest {
        let window = Rect::new(-1.0e6, -1.0e6, 2.0e6, 2.0e6);
        PageRequest { page, zoom: 1.0, scaling: 1.0, distance, tiles: tile_grid(size, 1.0, window) }
    }

    #[test]
    fn the_default_budget_is_the_byte_limit_of_the_media_frames() {
        assert_eq!(FrameBudgetLimits::default().bytes, DEFAULT_PAGE_CACHE_BUDGET);
    }

    #[test]
    fn a_page_of_the_usual_size_is_one_tile() {
        // A4 at 100 % on a display of two device pixels a point of the layout.
        let tiles = tile_grid(Size::new(793.7, 1122.5), 2.0, Rect::new(0.0, 0.0, 800.0, 1200.0));
        assert_eq!(1, tiles.len());
        assert_eq!(PixelSize::new(1588, 2245), tiles[0].pixels);
        assert_eq!(1588 * 2245 * 4, tiles[0].bytes());
        assert_eq!(Rect::new(0.0, 0.0, 794.0, 1122.5), tiles[0].rect);
    }

    #[test]
    fn a_large_page_is_cut_into_tiles_and_only_those_in_the_window_are_listed() {
        // 5000 x 4500 pixels: three columns and three rows of 2048 pixels, the last ones shorter.
        let size = Size::new(5000.0, 4500.0);
        let all = tile_grid(size, 1.0, Rect::new(0.0, 0.0, 5000.0, 4500.0));
        assert_eq!(9, all.len());
        let last = all.iter().find(|tile| tile.id == TileId { column: 2, row: 2 }).unwrap();
        assert_eq!(PixelSize::new(5000 - 4096, 4500 - 4096), last.pixels);
        // The bytes of the tiles are the bytes of the page.
        assert_eq!(5000 * 4500 * 4, all.iter().map(Tile::bytes).sum::<u64>());
        // A window over the top left corner and a little of its neighbours.
        let corner = tile_grid(size, 1.0, Rect::new(100.0, 100.0, 2000.0, 1000.0));
        let ids: Vec<TileId> = corner.iter().map(|tile| tile.id).collect();
        assert_eq!(vec![TileId { column: 0, row: 0 }, TileId { column: 1, row: 0 }], ids);
        // A window beside the page lists nothing.
        assert!(tile_grid(size, 1.0, Rect::new(6000.0, 0.0, 100.0, 100.0)).is_empty());
    }

    #[test]
    fn a_page_without_area_has_no_tiles() {
        assert!(tile_grid(Size::new(0.0, 100.0), 1.0, Rect::new(0.0, 0.0, 100.0, 100.0)).is_empty());
        assert!(tile_grid(Size::new(100.0, 100.0), f64::NAN, Rect::new(0.0, 0.0, 100.0, 100.0)).is_empty());
    }

    #[test]
    fn a_zoom_within_the_tolerance_keeps_the_textures() {
        assert!(same_zoom(1.0, 1.0));
        assert!(same_zoom(1.0, 1.001));
        assert!(!same_zoom(1.0, 1.1));
        assert!(!same_zoom(0.0, 1.0));
    }

    #[test]
    fn the_distance_of_a_page_to_the_viewport() {
        let viewport = Rect::new(0.0, 1000.0, 800.0, 600.0);
        assert_eq!(0.0, distance_to(Rect::new(0.0, 900.0, 800.0, 200.0), viewport));
        assert_eq!(100.0, distance_to(Rect::new(0.0, 700.0, 800.0, 200.0), viewport));
        assert_eq!(50.0, distance_to(Rect::new(0.0, 1650.0, 800.0, 200.0), viewport));
    }

    #[test]
    fn pages_get_textures_nearest_first_within_the_budget() {
        // Room for two pages of 100 x 100 pixels.
        let mut cache = PageTextureCache::new(2 * 100 * 100 * 4);
        let size = Size::new(100.0, 100.0);
        let granted = cache.update(vec![request(2, 300.0, size), request(0, 0.0, size), request(1, 10.0, size)]);
        assert_eq!(vec![0, 1], granted);
        assert_eq!(FrameBudgetUsage { frames: 2, bytes: 2 * 100 * 100 * 4 }, cache.usage());
        assert!(cache.page(2).is_none());
    }

    #[test]
    fn a_nearer_page_takes_the_textures_of_a_farther_one() {
        let mut cache = PageTextureCache::new(2 * 100 * 100 * 4);
        let size = Size::new(100.0, 100.0);
        assert_eq!(vec![0, 1], cache.update(vec![request(0, 0.0, size), request(1, 10.0, size)]));
        // Scrolled down: page 2 is in the viewport, page 0 has moved away.
        assert_eq!(vec![1, 2], cache.update(vec![request(0, 500.0, size), request(1, 0.0, size), request(2, 0.0, size)]));
        assert_eq!(2, cache.usage().frames);
    }

    #[test]
    fn a_page_over_the_budget_is_drawn_from_its_commands() {
        let mut cache = PageTextureCache::new(100 * 100 * 4);
        let granted = cache.update(vec![request(0, 0.0, Size::new(200.0, 200.0)), request(1, 10.0, Size::new(50.0, 50.0))]);
        // Page 0 does not fit; page 1 does.
        assert_eq!(vec![1], granted);
        assert_eq!(50 * 50 * 4, cache.usage().bytes);
    }

    #[test]
    fn a_page_asked_for_again_keeps_its_textures() {
        let mut cache = PageTextureCache::new(DEFAULT_PAGE_CACHE_BUDGET);
        let size = Size::new(100.0, 100.0);
        cache.update(vec![request(0, 0.0, size)]);
        let before = cache.sequence;
        assert_eq!(vec![0], cache.update(vec![request(0, 40.0, size)]));
        // Nothing was reserved again.
        assert_eq!(before, cache.sequence);
        assert_eq!(1, cache.usage().frames);
    }

    #[test]
    fn a_page_at_another_zoom_or_not_asked_for_gives_its_textures_back() {
        let mut cache = PageTextureCache::new(DEFAULT_PAGE_CACHE_BUDGET);
        let size = Size::new(100.0, 100.0);
        cache.update(vec![request(0, 0.0, size), request(1, 0.0, size)]);
        let mut zoomed = request(0, 0.0, Size::new(200.0, 200.0));
        zoomed.zoom = 2.0;
        assert_eq!(vec![0], cache.update(vec![zoomed]));
        assert_eq!(FrameBudgetUsage { frames: 1, bytes: 200 * 200 * 4 }, cache.usage());
        assert_eq!(2.0, cache.page(0).unwrap().0);
        cache.update(Vec::new());
        assert_eq!(FrameBudgetUsage::default(), cache.usage());
    }

    #[test]
    fn tiles_that_leave_the_window_are_given_back() {
        let mut cache = PageTextureCache::new(DEFAULT_PAGE_CACHE_BUDGET);
        let size = Size::new(5000.0, 4500.0);
        let all = PageRequest { page: 0, zoom: 1.0, scaling: 1.0, distance: 0.0, tiles: tile_grid(size, 1.0, Rect::new(0.0, 0.0, 5000.0, 4500.0)) };
        cache.update(vec![all]);
        assert_eq!(9, cache.usage().frames);
        let corner = PageRequest { page: 0, zoom: 1.0, scaling: 1.0, distance: 0.0, tiles: tile_grid(size, 1.0, Rect::new(0.0, 0.0, 100.0, 100.0)) };
        cache.update(vec![corner]);
        assert_eq!(FrameBudgetUsage { frames: 1, bytes: 2048 * 2048 * 4 }, cache.usage());
    }

    #[test]
    fn a_budget_of_nothing_gives_no_textures() {
        let mut cache = PageTextureCache::new(0);
        assert!(cache.update(vec![request(0, 0.0, Size::new(10.0, 10.0))]).is_empty());
    }
}
