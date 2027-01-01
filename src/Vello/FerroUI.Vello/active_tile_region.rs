//! Vello 16×16 active-tile dirty mask and kept-frame band integration backed by
//! [`PixelRegion`] (#2496).
//!
//! Vello's GPU compute and hybrid sparse-strip renderers partition the target
//! into 16×16 pixel tiles. Mapping canonical Y-X [`PixelRegion`] bands directly
//! onto tile bitmasks and disjoint dirty clusters lets sparse UI updates (such
//! as opposite-corner `TreeDataGrid` cells) skip untouched compute tiles instead
//! of inflating to a fullscreen AABB.

use crate::scene::VelloScenePixelRect;
use ferroui_rendering_contracts::platform::LtrbPixelRect;
use ferroui_rendering_contracts::{PixelRect, PixelRegion};

/// Tile edge length in device pixels matching Vello's 16×16 compute tile grid.
pub const VELLO_TILE_SIZE: i32 = 16;

/// Inline word buffer holding up to 32 `u64` words (2,048 tiles) on the stack
/// with zero heap allocation, spilling to `Vec<u64>` for larger viewports.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TileWords {
    Inline { buf: [u64; 32], len: usize },
    Heap(Vec<u64>),
}

impl TileWords {
    #[inline]
    fn zeroes(word_count: usize) -> Self {
        if word_count <= 32 {
            Self::Inline { buf: [0u64; 32], len: word_count }
        } else {
            Self::Heap(vec![0u64; word_count])
        }
    }

    #[inline]
    fn as_slice(&self) -> &[u64] {
        match self {
            Self::Inline { buf, len } => &buf[..*len],
            Self::Heap(v) => v.as_slice(),
        }
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [u64] {
        match self {
            Self::Inline { buf, len } => &mut buf[..*len],
            Self::Heap(v) => v.as_mut_slice(),
        }
    }
}

/// Compact 16×16 active-tile bitmask derived directly from canonical
/// [`PixelRegion`] bands.
///
/// Inline capacity holds 32 `u64` words (2,048 tiles = 512×1024 px) with zero
/// heap allocation; a 1920×1080 viewport (120×68 = 8,160 tiles) uses only 1 KiB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VelloActiveTileMask {
    tiles_x: u16,
    tiles_y: u16,
    words: TileWords,
    active_tiles: usize,
}

impl VelloActiveTileMask {
    /// Builds a 16×16 active-tile dirty mask for a `(width, height)` target from
    /// a canonical [`PixelRegion`].
    pub fn from_pixel_region(region: &PixelRegion, width: u16, height: u16) -> Self {
        let tiles_x = width.div_ceil(VELLO_TILE_SIZE as u16);
        let tiles_y = height.div_ceil(VELLO_TILE_SIZE as u16);
        let total_tiles = usize::from(tiles_x) * usize::from(tiles_y);
        let word_count = total_tiles.div_ceil(64);
        let mut words = TileWords::zeroes(word_count);

        if region.is_empty() || total_tiles == 0 {
            return Self {
                tiles_x,
                tiles_y,
                words,
                active_tiles: 0,
            };
        }

        let max_w = i32::from(width);
        let max_h = i32::from(height);
        let tx_max = usize::from(tiles_x);
        let word_slice = words.as_mut_slice();

        region.for_each_band(|y_top, y_bot, spans| {
            let cy0 = y_top.clamp(0, max_h);
            let cy1 = y_bot.clamp(0, max_h);
            if cy0 >= cy1 {
                return;
            }
            let ty0 = (cy0 / VELLO_TILE_SIZE) as usize;
            let ty1 = ((cy1 + VELLO_TILE_SIZE - 1) / VELLO_TILE_SIZE) as usize;

            for pair in spans.chunks_exact(2) {
                let cx0 = pair[0].clamp(0, max_w);
                let cx1 = pair[1].clamp(0, max_w);
                if cx0 >= cx1 {
                    continue;
                }
                let tx0 = (cx0 / VELLO_TILE_SIZE) as usize;
                let tx1 = ((cx1 + VELLO_TILE_SIZE - 1) / VELLO_TILE_SIZE) as usize;
                for ty in ty0..ty1 {
                    let row_base = ty * tx_max;
                    set_bit_range(word_slice, row_base + tx0, row_base + tx1);
                }
            }
        });

        let active_tiles = words.as_slice().iter().map(|w| w.count_ones() as usize).sum();
        Self {
            tiles_x,
            tiles_y,
            words,
            active_tiles,
        }
    }

    /// Builds a 16×16 active-tile dirty mask from a raw slice of pixel rects
    /// by first canonicalizing them into a [`PixelRegion`].
    pub fn from_scene_rects(rects: &[VelloScenePixelRect], width: u16, height: u16) -> Self {
        let region = pixel_region_from_scene_rects(rects, width, height);
        Self::from_pixel_region(&region, width, height)
    }

    /// Number of horizontal 16-pixel tiles.
    #[inline]
    pub const fn tiles_x(&self) -> u16 {
        self.tiles_x
    }

    /// Number of vertical 16-pixel tiles.
    #[inline]
    pub const fn tiles_y(&self) -> u16 {
        self.tiles_y
    }

    /// Total number of 16×16 tiles covering the target.
    #[inline]
    pub fn total_tile_count(&self) -> usize {
        usize::from(self.tiles_x) * usize::from(self.tiles_y)
    }

    /// Number of 16×16 tiles touched by the dirty [`PixelRegion`].
    #[inline]
    pub const fn active_tile_count(&self) -> usize {
        self.active_tiles
    }

    /// Fraction of target tiles that are dirty (`0.0..=1.0`).
    #[inline]
    pub fn active_tile_ratio(&self) -> f64 {
        let total = self.total_tile_count();
        if total == 0 {
            0.0
        } else {
            self.active_tiles as f64 / total as f64
        }
    }

    /// Returns `true` if tile `(tx, ty)` intersects the dirty region.
    #[inline]
    pub fn is_tile_active(&self, tx: u16, ty: u16) -> bool {
        if tx >= self.tiles_x || ty >= self.tiles_y {
            return false;
        }
        let bit = usize::from(ty) * usize::from(self.tiles_x) + usize::from(tx);
        ((self.words.as_slice()[bit >> 6] >> (bit & 63)) & 1) != 0
    }

    /// Returns the raw packed 64-bit tile-mask words (row-major by tile row).
    #[inline]
    pub fn words(&self) -> &[u64] {
        self.words.as_slice()
    }
}

#[inline]
fn set_bit_range(words: &mut [u64], start_bit: usize, end_bit: usize) {
    if start_bit >= end_bit {
        return;
    }
    let first_word = start_bit >> 6;
    let last_word = (end_bit - 1) >> 6;
    let start_mask = u64::MAX << (start_bit & 63);
    let end_rem = end_bit & 63;
    let end_mask = if end_rem == 0 {
        u64::MAX
    } else {
        (1u64 << end_rem) - 1
    };

    if first_word == last_word {
        words[first_word] |= start_mask & end_mask;
    } else {
        words[first_word] |= start_mask;
        for word in &mut words[first_word + 1..last_word] {
            *word = u64::MAX;
        }
        words[last_word] |= end_mask;
    }
}

/// Canonicalizes a slice of [`VelloScenePixelRect`]s into a clamped
/// [`PixelRegion`].
pub fn pixel_region_from_scene_rects(
    rects: &[VelloScenePixelRect],
    width: u16,
    height: u16,
) -> PixelRegion {
    let mut ltrbs: Vec<LtrbPixelRect> = Vec::with_capacity(rects.len());
    let max_w = i32::from(width);
    let max_h = i32::from(height);
    for r in rects {
        let x0 = i32::from(r.x0).clamp(0, max_w);
        let y0 = i32::from(r.y0).clamp(0, max_h);
        let x1 = i32::from(r.x1).clamp(0, max_w);
        let y1 = i32::from(r.y1).clamp(0, max_h);
        if x0 < x1 && y0 < y1 {
            ltrbs.push(LtrbPixelRect::new(x0, y0, x1, y1));
        }
    }
    PixelRegion::from_ltrb_rects(&ltrbs)
}

/// Returns minimal disjoint, debanded scissor/clear passes for kept-frame
/// compositing clipped to `(width, height)`.
pub fn debanded_clear_rects(
    region: &PixelRegion,
    width: u16,
    height: u16,
) -> Vec<VelloScenePixelRect> {
    let mut out = Vec::with_capacity(region.rect_count());
    let max_w = i32::from(width);
    let max_h = i32::from(height);
    for r in region.ltrb_rects() {
        let x0 = r.left.clamp(0, max_w) as u16;
        let y0 = r.top.clamp(0, max_h) as u16;
        let x1 = r.right.clamp(0, max_w) as u16;
        let y1 = r.bottom.clamp(0, max_h) as u16;
        if x0 < x1 && y0 < y1 {
            out.push(VelloScenePixelRect { x0, y0, x1, y1 });
        }
    }
    out
}

/// Partitions a sparse [`PixelRegion`] into at most `max_clusters` disjoint
/// kept-frame dirty clusters (aligned to pixel bounds), avoiding fullscreen
/// AABB inflation when dirty updates sit in opposite corners of the viewport.
pub fn dirty_tile_clusters(
    region: &PixelRegion,
    width: u16,
    height: u16,
    max_clusters: usize,
) -> Vec<VelloScenePixelRect> {
    if region.is_empty() || width == 0 || height == 0 {
        return Vec::new();
    }
    let mut clipped = region.clone();
    clipped.intersect_rect(PixelRect::new(0, 0, i32::from(width), i32::from(height)));
    if clipped.is_empty() {
        return Vec::new();
    }

    let cap = max_clusters.max(1);
    let mut budgeted = Vec::new();
    clipped.collect_budgeted_rects(cap, &mut budgeted);

    // Ensure budgeted cluster AABBs are strictly disjoint by merging any
    // overlapping clusters so kept-frame passes never double-clear or double-blend.
    loop {
        let mut merged_any = false;
        'outer: for i in 0..budgeted.len() {
            for j in (i + 1)..budgeted.len() {
                let a = budgeted[i];
                let b = budgeted[j];
                if a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom {
                    budgeted[i] = a.union(b);
                    budgeted.swap_remove(j);
                    merged_any = true;
                    break 'outer;
                }
            }
        }
        if !merged_any {
            break;
        }
    }

    use ferroui_system::collections::SharedSort;
    budgeted.sort_shared_by(|a, b| a.top.cmp(&b.top).then_with(|| a.left.cmp(&b.left)));
    budgeted
        .into_iter()
        .map(|r| VelloScenePixelRect {
            x0: r.left as u16,
            y0: r.top as u16,
            x1: r.right as u16,
            y1: r.bottom as u16,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_corner_ticks_activate_only_corner_16x16_tiles() {
        // 1920x1080 viewport with two 24x24 cells ticking in opposite corners.
        let region = PixelRegion::from_rects(&[
            PixelRect::new(4, 4, 24, 24),
            PixelRect::new(1892, 1052, 24, 24),
        ]);
        let mask = VelloActiveTileMask::from_pixel_region(&region, 1920, 1080);

        assert_eq!(mask.tiles_x(), 120);
        assert_eq!(mask.tiles_y(), 68);
        assert_eq!(mask.total_tile_count(), 8160);
        // Top-left (4..28, 4..28) touches tiles [0..2) x [0..2) = 4 tiles;
        // bottom-right (1892..1916, 1052..1076) touches [118..120) x [65..68) = 6 tiles -> 10 total.
        assert_eq!(mask.active_tile_count(), 10);
        assert!(mask.active_tile_ratio() < 0.002);
        assert!(mask.is_tile_active(0, 0));
        assert!(mask.is_tile_active(1, 1));
        assert!(!mask.is_tile_active(60, 34));
        assert!(mask.is_tile_active(118, 65));
        assert!(mask.is_tile_active(119, 67));

        // Clusters stay separated instead of inflating to 1920x1080.
        let clusters = dirty_tile_clusters(&region, 1920, 1080, 4);
        assert_eq!(clusters.len(), 2);
        let cluster_area: u64 = clusters
            .iter()
            .map(|c| u64::from(c.x1 - c.x0) * u64::from(c.y1 - c.y0))
            .sum();
        assert_eq!(cluster_area, 2 * 24 * 24);
    }

    #[test]
    fn overlapping_scene_rects_deband_to_disjoint_clear_passes() {
        let dirty = [
            VelloScenePixelRect { x0: 10, y0: 10, x1: 60, y1: 50 },
            VelloScenePixelRect { x0: 40, y0: 10, x1: 90, y1: 50 },
        ];
        let region = pixel_region_from_scene_rects(&dirty, 200, 200);
        let clear = debanded_clear_rects(&region, 200, 200);
        assert_eq!(clear.as_slice(), &[VelloScenePixelRect { x0: 10, y0: 10, x1: 90, y1: 50 }]);
    }
}
