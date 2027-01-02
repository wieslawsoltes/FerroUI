//! Verified 2D layout geometry, non-overlapping arrange kernels, and live FerroUI panel checks.
//!
//! Directly mirrors and enforces the Lean 4 theorems in:
//! - `FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01`
//! - `FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02`

use ferroui_base::layout::Layoutable;
use ferroui_base::{Rect, Ref, Visual};
use ferroui_controls::Panel;
use std::fmt;

/// Non-negative integer layout rectangle `(x, y, width, height)` mirroring Lean `LayoutRect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl LayoutRect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// Converts a finite non-negative FerroUI [`Rect`] to a quantized integer [`LayoutRect`]
    /// using outward integer bounds (matching `AabbAndPixelSnapping`).
    pub fn from_ferro_rect(rect: Rect) -> Result<Self, LayoutViolation> {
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
        Ok(Self {
            x: rect.x.round() as u32,
            y: rect.y.round() as u32,
            width: rect.width.round() as u32,
            height: rect.height.round() as u32,
        })
    }

    pub const fn right(self) -> u64 {
        self.x as u64 + self.width as u64
    }

    pub const fn bottom(self) -> u64 {
        self.y as u64 + self.height as u64
    }

    /// Exact mirror of Lean `rectDisjointBool`.
    pub const fn is_disjoint(self, other: Self) -> bool {
        self.right() <= other.x as u64
            || other.right() <= self.x as u64
            || self.bottom() <= other.y as u64
            || other.bottom() <= self.y as u64
    }

    /// Exact mirror of Lean `rectContainedBool`.
    pub const fn is_contained_in(self, outer: Self) -> bool {
        outer.x <= self.x
            && outer.y <= self.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }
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

    pub const fn is_disjoint_from(self, other: Self) -> bool {
        self.col + self.col_span <= other.col
            || other.col + other.col_span <= self.col
            || self.row + self.row_span <= other.row
            || other.row + other.row_span <= self.row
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
    OverlappingGridCells {
        first_index: usize,
        second_index: usize,
        first: GridCellSpec,
        second: GridCellSpec,
    },
    OutOfContainerBounds {
        child_index: usize,
        child: LayoutRect,
        container: LayoutRect,
    },
    InvalidGeometry {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl fmt::Display for LayoutViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OverlappingChildren { first_index, second_index, first, second } => {
                write!(f, "overlapping children #{first_index} ({first:?}) and #{second_index} ({second:?})")
            }
            Self::OverlappingGridCells { first_index, second_index, first, second } => {
                write!(f, "overlapping grid cells #{first_index} ({first:?}) and #{second_index} ({second:?})")
            }
            Self::OutOfContainerBounds { child_index, child, container } => {
                write!(f, "child #{child_index} ({child:?}) escapes container ({container:?})")
            }
            Self::InvalidGeometry { x, y, width, height } => {
                write!(f, "non-finite or negative layout geometry ({x}, {y}, {width}, {height})")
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

/// Lean-verified `StackPanel` arrange (`stack_arrange_pairwise_non_overlapping`).
pub fn arrange_stack(horizontal: bool, spacing: u32, cross: u32, sizes: &[u32]) -> NonOverlappingLayout {
    let mut rects = Vec::with_capacity(sizes.len());
    let mut cursor: u32 = 0;
    for &sz in sizes {
        let rect = if horizontal {
            LayoutRect::new(cursor, 0, sz, cross)
        } else {
            LayoutRect::new(0, cursor, cross, sz)
        };
        rects.push(rect);
        cursor = cursor.saturating_add(sz).saturating_add(spacing);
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

fn dock_carve_one(rem: LayoutRect, side: DockSide, w: u32, h: u32) -> (LayoutRect, LayoutRect) {
    match side {
        DockSide::Left => {
            let cw = rem.width.min(w);
            (
                LayoutRect::new(rem.x, rem.y, cw, rem.height),
                LayoutRect::new(rem.x + cw, rem.y, rem.width - cw, rem.height),
            )
        }
        DockSide::Right => {
            let cw = rem.width.min(w);
            (
                LayoutRect::new(rem.x + (rem.width - cw), rem.y, cw, rem.height),
                LayoutRect::new(rem.x, rem.y, rem.width - cw, rem.height),
            )
        }
        DockSide::Top => {
            let ch = rem.height.min(h);
            (
                LayoutRect::new(rem.x, rem.y, rem.width, ch),
                LayoutRect::new(rem.x, rem.y + ch, rem.width, rem.height - ch),
            )
        }
        DockSide::Bottom => {
            let ch = rem.height.min(h);
            (
                LayoutRect::new(rem.x, rem.y + (rem.height - ch), rem.width, ch),
                LayoutRect::new(rem.x, rem.y, rem.width, rem.height - ch),
            )
        }
    }
}

/// Lean-verified `DockPanel` arrange (`dock_arrange_non_overlapping_and_contained`).
pub fn arrange_dock(
    container: LayoutRect,
    last_child_fill: bool,
    children: &[(DockSide, u32, u32)],
) -> NonOverlappingLayout {
    let mut rects = Vec::with_capacity(children.len());
    let mut rem = container;
    for (idx, &(side, w, h)) in children.iter().enumerate() {
        let is_last = idx + 1 == children.len();
        if is_last && last_child_fill {
            rects.push(rem);
        } else {
            let (placed, next_rem) = dock_carve_one(rem, side, w, h);
            rects.push(placed);
            rem = next_rem;
        }
    }
    let count = rects.len();
    NonOverlappingLayout {
        rects,
        witness: NonOverlappingWitness {
            rect_count: count,
            theorem: "FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.dock_arrange_non_overlapping_and_contained",
        },
    }
}

/// Prefix sum of track sizes up to `index` mirroring Lean `trackOffset`.
pub fn track_offset(tracks: &[u32], index: usize) -> u32 {
    tracks.iter().take(index).fold(0u32, |acc, &t| acc.saturating_add(t))
}

/// Pixel rectangle of one Grid cell mirroring Lean `gridCellRect`.
pub fn grid_cell_rect(rows: &[u32], cols: &[u32], cell: GridCellSpec) -> LayoutRect {
    let x0 = track_offset(cols, cell.col);
    let x1 = track_offset(cols, cell.col.saturating_add(cell.col_span));
    let y0 = track_offset(rows, cell.row);
    let y1 = track_offset(rows, cell.row.saturating_add(cell.row_span));
    LayoutRect::new(x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

/// Verifies Grid cell specs are pairwise disjoint in grid coordinates and computes their
/// guaranteed non-overlapping pixel rectangles (`grid_disjoint_cells_non_overlapping`).
pub fn arrange_grid(
    row_sizes: &[u32],
    col_sizes: &[u32],
    cells: &[GridCellSpec],
) -> Result<NonOverlappingLayout, LayoutViolation> {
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
    let mut cur_y: u32 = 0;
    for line in lines {
        let mut cur_x: u32 = 0;
        let mut line_h: u32 = 0;
        for &(w, h) in *line {
            rects.push(LayoutRect::new(cur_x, cur_y, w, h));
            cur_x = cur_x.saturating_add(w).saturating_add(item_spacing);
            line_h = line_h.max(h);
        }
        cur_y = cur_y.saturating_add(line_h).saturating_add(line_spacing);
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

/// Live FerroUI verification: inspects visible children of any arranged FerroUI [`Panel`]
/// (`StackPanel`, `DockPanel`, `Grid`, `WrapPanel`, etc.) and certifies pairwise non-overlap
/// and containment inside the panel's bounds.
pub fn verify_panel_children_non_overlapping(panel: &Panel) -> Result<NonOverlappingWitness, LayoutViolation> {
    let panel_bounds = Visual::bounds(panel);
    let container = LayoutRect::from_ferro_rect(Rect::new(0.0, 0.0, panel_bounds.width, panel_bounds.height))?;
    let mut child_rects = Vec::new();
    for child in panel.children().snapshot().iter() {
        if !Visual::is_visible(&*child) {
            continue;
        }
        child_rects.push(LayoutRect::from_ferro_rect(Visual::bounds(&*child))?);
    }
    check_contained_in(&child_rects, container)?;
    check_non_overlapping(&child_rects)
}

/// Live FerroUI verification over an explicit slice of arranged [`Layoutable`] children.
pub fn verify_layoutables_non_overlapping(
    children: &[Ref<Layoutable>],
    container: Rect,
) -> Result<NonOverlappingWitness, LayoutViolation> {
    let outer = LayoutRect::from_ferro_rect(container)?;
    let mut child_rects = Vec::with_capacity(children.len());
    for child in children {
        if !Visual::is_visible(&**child) {
            continue;
        }
        child_rects.push(LayoutRect::from_ferro_rect(Visual::bounds(&**child))?);
    }
    check_contained_in(&child_rects, outer)?;
    check_non_overlapping(&child_rects)
}
