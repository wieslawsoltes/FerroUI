//! Verified 2D layout geometry, non-overlapping arrange kernels, ProGPU scissor/clip parity,
//! and live FerroUI panel checks.
//!
//! Directly mirrors and enforces the Lean 4 theorems in:
//! - `FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01`
//! - `FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02`
//! - `FerroLean.Interconnected.VerifiedSpecsEndToEndBridge`

use ferroui_base::layout::Layoutable;
use ferroui_base::{Rect, Ref, Visual};
use ferroui_controls::Panel;
use std::fmt;

/// Maximum finite `f64` coordinate representable exactly as an integer (`2^53`).
const MAX_EXACT_F64_INT: f64 = 9_007_199_254_740_992.0;

/// Non-negative integer layout rectangle `(x, y, width, height)` mirroring Lean `LayoutRect`.
///
/// Uses `u64` coordinates with `u128` right/bottom projections so arranging any realistic slice of
/// `u32` child extents can never silently saturate or wrap into false overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutRect {
    pub x: u64,
    pub y: u64,
    pub width: u64,
    pub height: u64,
}

impl LayoutRect {
    pub const fn new(x: u64, y: u64, width: u64, height: u64) -> Self {
        Self { x, y, width, height }
    }

    /// Converts a finite non-negative FerroUI [`Rect`] to a quantized integer [`LayoutRect`]
    /// using **true outward integer bounds** (`floor(x)`, `floor(y)`, `ceil(x + w)`, `ceil(y + h)`),
    /// matching Lean `AabbAndPixelSnapping`.
    pub fn from_ferro_rect(rect: Rect) -> Result<Self, LayoutViolation> {
        Self::from_ferro_rect_outward(rect)
    }

    /// True outward integer snapping (`[floor(x), ceil(x + w)] × [floor(y), ceil(y + h)]`).
    pub fn from_ferro_rect_outward(rect: Rect) -> Result<Self, LayoutViolation> {
        validate_ferro_rect(rect)?;
        let right_f = rect.x + rect.width;
        let bottom_f = rect.y + rect.height;
        if !right_f.is_finite() || !bottom_f.is_finite() || right_f > MAX_EXACT_F64_INT || bottom_f > MAX_EXACT_F64_INT {
            return Err(LayoutViolation::InvalidGeometry {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            });
        }
        let x0 = rect.x.floor() as u64;
        let y0 = rect.y.floor() as u64;
        let x1 = right_f.ceil() as u64;
        let y1 = bottom_f.ceil() as u64;
        Ok(Self {
            x: x0,
            y: y0,
            width: x1.saturating_sub(x0),
            height: y1.saturating_sub(y0),
        })
    }

    /// Fixed-point quantized conversion (`scale` subpixels per DIP, e.g. `64` for 1/64 px).
    pub fn from_ferro_rect_scaled(rect: Rect, scale: u32) -> Result<Self, LayoutViolation> {
        if scale == 0 {
            return Err(LayoutViolation::InvalidGeometry {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            });
        }
        validate_ferro_rect(rect)?;
        let s = scale as f64;
        let x0_f = (rect.x * s).floor();
        let y0_f = (rect.y * s).floor();
        let x1_f = ((rect.x + rect.width) * s).ceil();
        let y1_f = ((rect.y + rect.height) * s).ceil();
        if !x1_f.is_finite() || !y1_f.is_finite() || x1_f > MAX_EXACT_F64_INT || y1_f > MAX_EXACT_F64_INT {
            return Err(LayoutViolation::InvalidGeometry {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            });
        }
        let x0 = x0_f as u64;
        let y0 = y0_f as u64;
        let x1 = x1_f as u64;
        let y1 = y1_f as u64;
        Ok(Self {
            x: x0,
            y: y0,
            width: x1.saturating_sub(x0),
            height: y1.saturating_sub(y0),
        })
    }

    pub const fn right(self) -> u128 {
        self.x as u128 + self.width as u128
    }

    pub const fn bottom(self) -> u128 {
        self.y as u128 + self.height as u128
    }

    /// Exact mirror of Lean `rectDisjointBool`.
    pub const fn is_disjoint(self, other: Self) -> bool {
        self.right() <= other.x as u128
            || other.right() <= self.x as u128
            || self.bottom() <= other.y as u128
            || other.bottom() <= self.y as u128
    }

    /// Exact mirror of Lean `rectContainedBool`.
    pub const fn is_contained_in(self, outer: Self) -> bool {
        outer.x <= self.x
            && outer.y <= self.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// Lifts this verified `LayoutRect` into a ProGPU scissor/clip rectangle matching
    /// `ProGpuLean.Interconnected.SceneReplayMaskHitPipeline.ClipRect`.
    pub const fn to_progpu_clip(self) -> ProGpuClipRect {
        ProGpuClipRect {
            x0: self.x as i128,
            y0: self.y as i128,
            x1: self.right() as i128,
            y1: self.bottom() as i128,
        }
    }
}

/// ProGPU scissor/clip rectangle `[x0, x1] × [y0, y1]` mirroring
/// `FerroLean.Interconnected.VerifiedSpecsEndToEndBridge.ProGpuClipRect` and
/// `ProGpuLean.Interconnected.SceneReplayMaskHitPipeline.ClipRect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProGpuClipRect {
    pub x0: i128,
    pub y0: i128,
    pub x1: i128,
    pub y1: i128,
}

impl ProGpuClipRect {
    pub const fn new(x0: i128, y0: i128, x1: i128, y1: i128) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub const fn intersect(self, other: Self) -> Self {
        Self {
            x0: if self.x0 > other.x0 { self.x0 } else { other.x0 },
            y0: if self.y0 > other.y0 { self.y0 } else { other.y0 },
            x1: if self.x1 < other.x1 { self.x1 } else { other.x1 },
            y1: if self.y1 < other.y1 { self.y1 } else { other.y1 },
        }
    }

    pub const fn contains(self, px: i128, py: i128) -> bool {
        self.x0 <= px && px <= self.x1 && self.y0 <= py && py <= self.y1
    }

    pub const fn strict_interior(self, px: i128, py: i128) -> bool {
        self.x0 < px && px < self.x1 && self.y0 < py && py < self.y1
    }
}

fn validate_ferro_rect(rect: Rect) -> Result<(), LayoutViolation> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.x < 0.0
        || rect.y < 0.0
        || rect.width < 0.0
        || rect.height < 0.0
    {
        return Err(LayoutViolation::InvalidGeometry {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        });
    }
    Ok(())
}

/// Exact `f64` interior disjointness check (zero false negatives on subpixel overlaps and zero
/// false positives on touching fractional boundaries like `[0.0, 10.5)` and `[10.5, 20.0)`).
pub fn ferro_rects_disjoint(a: Rect, b: Rect) -> bool {
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y
}

/// Exact `f64` containment check with a 1e-6 DIP tolerance for floating-point summation noise.
pub fn ferro_rect_contained_in(inner: Rect, outer: Rect) -> bool {
    const EPS: f64 = 1e-6;
    outer.x - EPS <= inner.x
        && outer.y - EPS <= inner.y
        && inner.x + inner.width <= outer.x + outer.width + EPS
        && inner.y + inner.height <= outer.y + outer.height + EPS
}

/// Dock side matching Lean `DockSide` and `ferroui_controls::Dock`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DockSide {
    Left,
    Top,
    Right,
    Bottom,
}

/// Declarative Grid cell placement `(row, col, row_span, col_span)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridCellSpec {
    pub row: usize,
    pub col: usize,
    pub row_span: usize,
    pub col_span: usize,
}

impl GridCellSpec {
    pub const fn new(row: usize, col: usize, row_span: usize, col_span: usize) -> Self {
        Self { row, col, row_span, col_span }
    }

    pub const fn is_valid(self) -> bool {
        self.row_span > 0 && self.col_span > 0
    }

    /// Overflow-free disjointness test in grid index space (`u128` spans).
    pub const fn is_disjoint_from(self, other: Self) -> bool {
        (self.col as u128) + (self.col_span as u128) <= other.col as u128
            || (other.col as u128) + (other.col_span as u128) <= self.col as u128
            || (self.row as u128) + (self.row_span as u128) <= other.row as u128
            || (other.row as u128) + (other.row_span as u128) <= self.row as u128
    }
}

/// Violation reported when a layout breaks a Lean-verified non-overlap or containment invariant.
#[derive(Clone, Debug, PartialEq)]
pub enum LayoutViolation {
    OverlappingChildren {
        first_index: usize,
        second_index: usize,
        first: LayoutRect,
        second: LayoutRect,
    },
    SubpixelOverlap {
        first_index: usize,
        second_index: usize,
        first: Rect,
        second: Rect,
    },
    OverlappingGridCells {
        first_index: usize,
        second_index: usize,
        first: GridCellSpec,
        second: GridCellSpec,
    },
    InvalidGridSpan {
        cell_index: usize,
        cell: GridCellSpec,
    },
    OutOfContainerBounds {
        child_index: usize,
        child: LayoutRect,
        container: LayoutRect,
    },
    SubpixelOutOfBounds {
        child_index: usize,
        child: Rect,
        container: Rect,
    },
    InvalidGeometry {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    CoordinateOverflow {
        context: &'static str,
    },
}

impl fmt::Display for LayoutViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OverlappingChildren { first_index, second_index, first, second } => {
                write!(f, "overlapping children #{first_index} ({first:?}) and #{second_index} ({second:?})")
            }
            Self::SubpixelOverlap { first_index, second_index, first, second } => {
                write!(f, "subpixel-overlapping children #{first_index} ({first:?}) and #{second_index} ({second:?})")
            }
            Self::OverlappingGridCells { first_index, second_index, first, second } => {
                write!(f, "overlapping grid cells #{first_index} ({first:?}) and #{second_index} ({second:?})")
            }
            Self::InvalidGridSpan { cell_index, cell } => {
                write!(f, "grid cell #{cell_index} has zero row_span or col_span ({cell:?})")
            }
            Self::OutOfContainerBounds { child_index, child, container } => {
                write!(f, "child #{child_index} ({child:?}) escapes container ({container:?})")
            }
            Self::SubpixelOutOfBounds { child_index, child, container } => {
                write!(f, "child #{child_index} ({child:?}) escapes container ({container:?})")
            }
            Self::InvalidGeometry { x, y, width, height } => {
                write!(f, "non-finite, negative, or out-of-range layout geometry ({x}, {y}, {width}, {height})")
            }
            Self::CoordinateOverflow { context } => {
                write!(f, "integer coordinate overflow during verified layout ({context})")
            }
        }
    }
}

impl std::error::Error for LayoutViolation {}

/// Proof-carrying witness certifying that a slice of rectangles is pairwise non-overlapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonOverlappingWitness {
    rect_count: usize,
    theorem: &'static str,
}

impl NonOverlappingWitness {
    pub const fn rect_count(&self) -> usize {
        self.rect_count
    }

    pub const fn certifying_theorem(&self) -> &'static str {
        self.theorem
    }
}

/// Proof-carrying arranged layout whose rectangles are guaranteed pairwise non-overlapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonOverlappingLayout {
    rects: Vec<LayoutRect>,
    witness: NonOverlappingWitness,
}

impl NonOverlappingLayout {
    pub fn rects(&self) -> &[LayoutRect] {
        &self.rects
    }

    pub fn witness(&self) -> &NonOverlappingWitness {
        &self.witness
    }
}

/// Exact mirror of Lean `checkNonOverlapping` (proved sound and complete by
/// `check_non_overlapping_sound_complete`).
pub fn check_non_overlapping_bool(rects: &[LayoutRect]) -> bool {
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if !rects[i].is_disjoint(rects[j]) {
                return false;
            }
        }
    }
    true
}

/// Verifies pairwise non-overlapping constraints across `rects`, returning a witness or
/// the first offending sibling pair.
pub fn check_non_overlapping(rects: &[LayoutRect]) -> Result<NonOverlappingWitness, LayoutViolation> {
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if !rects[i].is_disjoint(rects[j]) {
                return Err(LayoutViolation::OverlappingChildren {
                    first_index: i,
                    second_index: j,
                    first: rects[i],
                    second: rects[j],
                });
            }
        }
    }
    Ok(NonOverlappingWitness {
        rect_count: rects.len(),
        theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.check_non_overlapping_sound_complete",
    })
}

/// Verifies every rectangle in `rects` is strictly contained within `container`.
pub fn check_contained_in(rects: &[LayoutRect], container: LayoutRect) -> Result<(), LayoutViolation> {
    for (idx, &rect) in rects.iter().enumerate() {
        if !rect.is_contained_in(container) {
            return Err(LayoutViolation::OutOfContainerBounds { child_index: idx, child: rect, container });
        }
    }
    Ok(())
}

/// Overflow-checked Lean-verified `StackPanel` arrange (`stack_arrange_pairwise_non_overlapping`).
pub fn try_arrange_stack(
    horizontal: bool,
    spacing: u64,
    cross: u64,
    sizes: &[u64],
) -> Result<NonOverlappingLayout, LayoutViolation> {
    let mut rects = Vec::with_capacity(sizes.len());
    let mut cursor: u64 = 0;
    for &sz in sizes {
        let rect = if horizontal {
            LayoutRect::new(cursor, 0, sz, cross)
        } else {
            LayoutRect::new(0, cursor, cross, sz)
        };
        rects.push(rect);
        cursor = cursor
            .checked_add(sz)
            .and_then(|c| c.checked_add(spacing))
            .ok_or(LayoutViolation::CoordinateOverflow { context: "arrange_stack" })?;
    }
    let count = rects.len();
    Ok(NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.stack_arrange_pairwise_non_overlapping",
        },
    })
}

/// Lean-verified `StackPanel` arrange (`stack_arrange_pairwise_non_overlapping`) over `u32` extents
/// accumulated safely in `u64` without overflow.
pub fn arrange_stack(horizontal: bool, spacing: u32, cross: u32, sizes: &[u32]) -> NonOverlappingLayout {
    let mut rects = Vec::with_capacity(sizes.len());
    let mut cursor: u64 = 0;
    for &sz in sizes {
        let sz64 = sz as u64;
        let rect = if horizontal {
            LayoutRect::new(cursor, 0, sz64, cross as u64)
        } else {
            LayoutRect::new(0, cursor, cross as u64, sz64)
        };
        rects.push(rect);
        cursor = cursor
            .checked_add(sz64)
            .and_then(|c| c.checked_add(spacing as u64))
            .expect("u64 stack cursor never overflows for realistic u32 slices");
    }
    let count = rects.len();
    NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.stack_arrange_pairwise_non_overlapping",
        },
    }
}

fn dock_carve_one(rem: LayoutRect, side: DockSide, w: u64, h: u64) -> Result<(LayoutRect, LayoutRect), LayoutViolation> {
    match side {
        DockSide::Left => {
            let cw = rem.width.min(w);
            let next_x = rem.x.checked_add(cw).ok_or(LayoutViolation::CoordinateOverflow { context: "dock_left" })?;
            Ok((
                LayoutRect::new(rem.x, rem.y, cw, rem.height),
                LayoutRect::new(next_x, rem.y, rem.width - cw, rem.height),
            ))
        }
        DockSide::Right => {
            let cw = rem.width.min(w);
            let px = rem
                .x
                .checked_add(rem.width - cw)
                .ok_or(LayoutViolation::CoordinateOverflow { context: "dock_right" })?;
            Ok((
                LayoutRect::new(px, rem.y, cw, rem.height),
                LayoutRect::new(rem.x, rem.y, rem.width - cw, rem.height),
            ))
        }
        DockSide::Top => {
            let ch = rem.height.min(h);
            let next_y = rem.y.checked_add(ch).ok_or(LayoutViolation::CoordinateOverflow { context: "dock_top" })?;
            Ok((
                LayoutRect::new(rem.x, rem.y, rem.width, ch),
                LayoutRect::new(rem.x, next_y, rem.width, rem.height - ch),
            ))
        }
        DockSide::Bottom => {
            let ch = rem.height.min(h);
            let py = rem
                .y
                .checked_add(rem.height - ch)
                .ok_or(LayoutViolation::CoordinateOverflow { context: "dock_bottom" })?;
            Ok((
                LayoutRect::new(rem.x, py, rem.width, ch),
                LayoutRect::new(rem.x, rem.y, rem.width, rem.height - ch),
            ))
        }
    }
}

/// Overflow-checked Lean-verified `DockPanel` arrange (`dock_arrange_non_overlapping_and_contained`).
pub fn try_arrange_dock(
    container: LayoutRect,
    last_child_fill: bool,
    children: &[(DockSide, u64, u64)],
) -> Result<NonOverlappingLayout, LayoutViolation> {
    if container.x.checked_add(container.width).is_none() || container.y.checked_add(container.height).is_none() {
        return Err(LayoutViolation::CoordinateOverflow { context: "arrange_dock_container" });
    }
    let mut rects = Vec::with_capacity(children.len());
    let mut rem = container;
    for (idx, &(side, w, h)) in children.iter().enumerate() {
        let is_last = idx + 1 == children.len();
        if is_last && last_child_fill {
            rects.push(rem);
        } else {
            let (placed, next_rem) = dock_carve_one(rem, side, w, h)?;
            rects.push(placed);
            rem = next_rem;
        }
    }
    let count = rects.len();
    Ok(NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.dock_arrange_non_overlapping_and_contained",
        },
    })
}

/// Lean-verified `DockPanel` arrange (`dock_arrange_non_overlapping_and_contained`).
pub fn arrange_dock(
    container: LayoutRect,
    last_child_fill: bool,
    children: &[(DockSide, u32, u32)],
) -> NonOverlappingLayout {
    let widened: Vec<(DockSide, u64, u64)> = children.iter().map(|&(s, w, h)| (s, w as u64, h as u64)).collect();
    try_arrange_dock(container, last_child_fill, &widened)
        .expect("arrange_dock requires container coordinates not to overflow u64")
}

/// Exact prefix sum of track sizes up to `index` mirroring Lean `trackOffset` (in `u64`, zero saturation).
pub fn track_offset(tracks: &[u32], index: usize) -> u64 {
    tracks
        .iter()
        .take(index)
        .fold(0u64, |acc, &t| acc.checked_add(t as u64).expect("track_offset u64 sum"))
}

/// Pixel rectangle of one Grid cell mirroring Lean `gridCellRect`.
pub fn grid_cell_rect(rows: &[u32], cols: &[u32], cell: GridCellSpec) -> LayoutRect {
    let x0 = track_offset(cols, cell.col);
    let x1 = track_offset(cols, cell.col.saturating_add(cell.col_span));
    let y0 = track_offset(rows, cell.row);
    let y1 = track_offset(rows, cell.row.saturating_add(cell.row_span));
    LayoutRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Verifies Grid cell specs have positive spans and are pairwise disjoint in grid coordinates,
/// returning their guaranteed non-overlapping pixel rectangles (`grid_disjoint_cells_non_overlapping`).
pub fn arrange_grid(
    row_sizes: &[u32],
    col_sizes: &[u32],
    cells: &[GridCellSpec],
) -> Result<NonOverlappingLayout, LayoutViolation> {
    for (idx, &cell) in cells.iter().enumerate() {
        if !cell.is_valid() {
            return Err(LayoutViolation::InvalidGridSpan { cell_index: idx, cell });
        }
    }
    for i in 0..cells.len() {
        for j in (i + 1)..cells.len() {
            if !cells[i].is_disjoint_from(cells[j]) {
                return Err(LayoutViolation::OverlappingGridCells {
                    first_index: i,
                    second_index: j,
                    first: cells[i],
                    second: cells[j],
                });
            }
        }
    }
    let rects: Vec<LayoutRect> = cells.iter().map(|&c| grid_cell_rect(row_sizes, col_sizes, c)).collect();
    let count = rects.len();
    Ok(NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.grid_disjoint_cells_non_overlapping",
        },
    })
}

/// Lean-verified multi-line `WrapPanel` arrange (`wrap_arrange_lines_non_overlapping`).
pub fn arrange_wrap(item_spacing: u32, line_spacing: u32, lines: &[&[(u32, u32)]]) -> NonOverlappingLayout {
    let mut rects = Vec::new();
    let mut cur_y: u64 = 0;
    for line in lines {
        let mut cur_x: u64 = 0;
        let mut line_h: u64 = 0;
        for &(w, h) in *line {
            let w64 = w as u64;
            let h64 = h as u64;
            rects.push(LayoutRect::new(cur_x, cur_y, w64, h64));
            cur_x = cur_x
                .checked_add(w64)
                .and_then(|c| c.checked_add(item_spacing as u64))
                .expect("wrap cur_x u64 sum");
            line_h = line_h.max(h64);
        }
        cur_y = cur_y
            .checked_add(line_h)
            .and_then(|c| c.checked_add(line_spacing as u64))
            .expect("wrap cur_y u64 sum");
    }
    let count = rects.len();
    NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.wrap_arrange_lines_non_overlapping",
        },
    }
}

/// Verifies exact `f64` containment and pairwise non-overlap across live FerroUI `Rect`s,
/// catching both integer and subpixel overlaps without rounding artifacts.
pub fn check_ferro_rects_contained_and_non_overlapping(
    child_rects: &[Rect],
    container: Rect,
) -> Result<NonOverlappingWitness, LayoutViolation> {
    validate_ferro_rect(container)?;
    for (idx, &rect) in child_rects.iter().enumerate() {
        validate_ferro_rect(rect)?;
        if !ferro_rect_contained_in(rect, container) {
            return Err(LayoutViolation::SubpixelOutOfBounds {
                child_index: idx,
                child: rect,
                container,
            });
        }
    }
    for i in 0..child_rects.len() {
        for j in (i + 1)..child_rects.len() {
            if !ferro_rects_disjoint(child_rects[i], child_rects[j]) {
                return Err(LayoutViolation::SubpixelOverlap {
                    first_index: i,
                    second_index: j,
                    first: child_rects[i],
                    second: child_rects[j],
                });
            }
        }
    }
    Ok(NonOverlappingWitness {
        rect_count: child_rects.len(),
        theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.check_non_overlapping_sound_complete",
    })
}

/// Live FerroUI verification: inspects visible children of any arranged FerroUI [`Panel`]
/// (`StackPanel`, `DockPanel`, `Grid`, `WrapPanel`, etc.) and certifies exact containment
/// and pairwise non-overlap inside the panel's bounds.
pub fn verify_panel_children_non_overlapping(panel: &Panel) -> Result<NonOverlappingWitness, LayoutViolation> {
    let panel_bounds = Visual::bounds(panel);
    let container = Rect::new(0.0, 0.0, panel_bounds.width, panel_bounds.height);
    let mut child_rects = Vec::new();
    for child in panel.children().snapshot().iter() {
        if !Visual::is_visible(&*child) {
            continue;
        }
        child_rects.push(Visual::bounds(&*child));
    }
    check_ferro_rects_contained_and_non_overlapping(&child_rects, container)
}

/// Live FerroUI verification over an explicit slice of arranged [`Layoutable`] children.
pub fn verify_layoutables_non_overlapping(
    children: &[Ref<Layoutable>],
    container: Rect,
) -> Result<NonOverlappingWitness, LayoutViolation> {
    let mut child_rects = Vec::with_capacity(children.len());
    for child in children {
        if !Visual::is_visible(&**child) {
            continue;
        }
        child_rects.push(Visual::bounds(&**child));
    }
    check_ferro_rects_contained_and_non_overlapping(&child_rects, container)
}
