//! What lies above the cells: pictures, charts and shapes, and the small charts in cells.

use crate::address::{CellRef, RangeRef};
use crate::control::FormControl;
use crate::formula::{Reference, StructureChange};
use crate::slicer::Slicer;
use crate::style::Color;
use std::any::Any;
use std::fmt::Debug;
use std::sync::Arc;

/// A place in a worksheet: a cell, and the distance from its corner in EMU (1/914400 inch).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marker {
    pub cell: CellRef,
    pub column_offset: i64,
    pub row_offset: i64,
}

/// Where a drawing is. Sizes are in EMU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Moves and grows with the cells between two places.
    TwoCells {
        from: Marker,
        to: Marker,
        behavior: AnchorBehavior,
    },
    /// Moves with a cell.
    OneCell {
        from: Marker,
        width: i64,
        height: i64,
    },
    Absolute {
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    },
}

impl Anchor {
    /// Between two cells without a place yet: what follows the cells like that is put there later.
    pub fn between_cells(behavior: AnchorBehavior) -> Self {
        Self::TwoCells { from: Marker::default(), to: Marker::default(), behavior }
    }
}

/// What happens to a drawing between two cells when rows or columns get another size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorBehavior {
    #[default]
    MoveAndSize,
    Move,
    Fixed,
}

/// What a drawing shows that this crate does not know: a chart, a shape. The crate that knows it
/// gets its own type back with [`DrawingPayload::as_any`].
pub trait DrawingPayload: Any + Debug + Send + Sync {
    fn as_any(&self) -> &dyn Any;

    /// The same content after the structure of a worksheet changed, where that changes it.
    fn after_change(&self, _sheet: &str, _change: StructureChange) -> Option<Arc<dyn DrawingPayload>> {
        None
    }

    /// The same content after a worksheet got another name.
    fn after_rename(&self, _old: &str, _new: &str) -> Option<Arc<dyn DrawingPayload>> {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub data: Arc<[u8]>,
    /// Such as `image/png`.
    pub content_type: Arc<str>,
    /// What is cut off at the left, top, right and bottom, in 1/1000 percent.
    pub crop: [i32; 4],
}

#[derive(Clone, Debug)]
pub enum DrawingContent {
    Picture(Picture),
    Slicer(Arc<Slicer>),
    Control(Arc<FormControl>),
    Other(Arc<dyn DrawingPayload>),
}

#[derive(Clone, Debug)]
pub struct Drawing {
    /// Unique in the worksheet.
    pub id: u32,
    pub name: Arc<str>,
    /// What screen readers say.
    pub description: Arc<str>,
    pub anchor: Anchor,
    /// In 1/60000 degrees, clockwise.
    pub rotation: i32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub is_hidden: bool,
    /// Protected with the worksheet.
    pub is_locked: bool,
    pub is_printed: bool,
    pub content: DrawingContent,
}

impl Drawing {
    /// A drawing as it is inserted: upright, seen, locked with the worksheet and printed.
    pub fn new(name: impl Into<Arc<str>>, anchor: Anchor, content: DrawingContent) -> Self {
        Self {
            id: 0,
            name: name.into(),
            description: "".into(),
            anchor,
            rotation: 0,
            flip_horizontal: false,
            flip_vertical: false,
            is_hidden: false,
            is_locked: true,
            is_printed: true,
            content,
        }
    }

    /// Follows inserted and deleted cells; `false` where all cells under it were deleted.
    pub(crate) fn change_structure(&mut self, change: StructureChange) -> bool {
        let at = |marker: &mut Marker, is_end: bool| -> bool {
            let moved = change.apply_to_range(RangeRef::cell(marker.cell));
            match (moved, change) {
                (Some(range), _) => {
                    marker.cell = range.start;
                    true
                }
                (None, StructureChange::DeleteRows { at, .. }) => {
                    marker.cell.row = at;
                    marker.row_offset = 0;
                    is_end
                }
                (None, StructureChange::DeleteColumns { at, .. }) => {
                    marker.cell.column = at;
                    marker.column_offset = 0;
                    is_end
                }
                _ => false,
            }
        };
        match &mut self.anchor {
            Anchor::TwoCells { from, to, .. } => {
                let (is_from_left, old_to) = (at(from, false), to.cell);
                let is_to_left = at(to, false);
                // The cell of the end is not under the drawing where its offset is 0.
                is_from_left || is_to_left || old_to == from.cell
            }
            Anchor::OneCell { from, .. } => {
                at(from, true);
                true
            }
            Anchor::Absolute { .. } => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparklineKind {
    #[default]
    Line,
    Column,
    /// Columns of one height, up for positive and down for negative numbers.
    WinLoss,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SparklineLimit {
    /// The lowest or the highest value of the sparkline itself.
    #[default]
    Individual,
    /// The lowest or the highest value of its group.
    Group,
    Custom(f64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptyCells {
    #[default]
    Gap,
    Zero,
    Connect,
}

/// How the sparklines of a group look.
#[derive(Clone, Debug, PartialEq)]
pub struct SparklineGroup {
    pub kind: SparklineKind,
    /// In points.
    pub line_weight: f64,
    pub color: Color,
    pub negative_color: Color,
    pub axis_color: Color,
    pub markers_color: Color,
    pub first_color: Color,
    pub last_color: Color,
    pub high_color: Color,
    pub low_color: Color,
    pub show_markers: bool,
    pub show_negative: bool,
    pub show_first: bool,
    pub show_last: bool,
    pub show_high: bool,
    pub show_low: bool,
    pub show_axis: bool,
    pub show_hidden_cells: bool,
    pub right_to_left: bool,
    pub empty_cells: EmptyCells,
    pub minimum: SparklineLimit,
    pub maximum: SparklineLimit,
    /// Dates that place the values along the axis.
    pub dates: Option<Reference>,
}

impl Default for SparklineGroup {
    fn default() -> Self {
        let accent = Color::theme(5, 0.0);
        Self {
            kind: SparklineKind::Line,
            line_weight: 0.75,
            color: Color::theme(4, -0.499_984_740_745_262),
            negative_color: accent,
            axis_color: Color::BLACK,
            markers_color: Color::theme(4, -0.499_984_740_745_262),
            first_color: Color::theme(4, 0.399_975_585_192_419),
            last_color: Color::theme(4, 0.399_975_585_192_419),
            high_color: Color::theme(4, 0.0),
            low_color: Color::theme(4, 0.0),
            show_markers: false,
            show_negative: false,
            show_first: false,
            show_last: false,
            show_high: false,
            show_low: false,
            show_axis: false,
            show_hidden_cells: false,
            right_to_left: false,
            empty_cells: EmptyCells::Gap,
            minimum: SparklineLimit::Individual,
            maximum: SparklineLimit::Individual,
            dates: None,
        }
    }
}

/// A chart in a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Sparkline {
    pub cell: CellRef,
    /// The values; `None` after their cells were deleted.
    pub source: Option<Reference>,
    /// Sparklines of a group share it.
    pub group: Arc<SparklineGroup>,
}
