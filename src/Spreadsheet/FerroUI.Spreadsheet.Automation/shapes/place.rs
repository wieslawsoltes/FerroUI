//! Where drawings are, in points from the corner of the worksheet.

use crate::range::{column_points, row_points};
use ferroui_drawingml::transform::EmuRect;
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Marker};
use ferroui_spreadsheet_core::worksheet::Axis;
use ferroui_spreadsheet_core::{CellRef, DigitWidth, Worksheet, MAX_COLUMNS, MAX_ROWS};

pub(crate) const EMU_PER_POINT: f64 = 12_700.0;

/// A rectangle in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn new(left: f64, top: f64, width: f64, height: f64) -> Self {
        Self { left, top, width, height }
    }

    pub fn right(&self) -> f64 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.top + self.height
    }

    pub fn of_emu(rect: EmuRect) -> Self {
        let points = |emu: i64| emu as f64 / EMU_PER_POINT;
        Self::new(points(rect.x), points(rect.y), points(rect.width), points(rect.height))
    }

    pub fn to_emu(self) -> EmuRect {
        let emu = |points: f64| (points * EMU_PER_POINT).round() as i64;
        EmuRect { x: emu(self.left), y: emu(self.top), width: emu(self.width), height: emu(self.height) }
    }

    /// The rectangle around both.
    pub fn union(self, other: Self) -> Self {
        let (left, top) = (self.left.min(other.left), self.top.min(other.top));
        Self::new(left, top, self.right().max(other.right()) - left, self.bottom().max(other.bottom()) - top)
    }
}

/// The index that a distance from the edge is in, and how far into it.
fn index_at(axis: &Axis, count: u32, usual: f64, size_of: impl Fn(f64) -> f64, at: f64) -> (u32, f64) {
    let at = at.max(0.0);
    let (mut place, mut next) = (0.0, 0);
    let within = |next: u32, size: f64, rest: f64| -> (u32, f64) {
        // A distance to an edge belongs to what begins there.
        let steps = (rest / size + 1e-9).floor();
        (next.saturating_add(steps as u32), (rest - steps * size).max(0.0))
    };
    for (first, last, entry) in axis.spans() {
        let gap = f64::from(first - next) * usual;
        if at < place + gap - 1e-9 {
            return within(next, usual, at - place);
        }
        place += gap;
        let size = if entry.is_hidden { 0.0 } else { entry.size.map_or(usual, &size_of) };
        let length = f64::from(last - first + 1) * size;
        if at < place + length - 1e-9 {
            return within(first, size, at - place);
        }
        place += length;
        next = last + 1;
    }
    if usual <= 0.0 || next >= count {
        return (next.min(count - 1), 0.0);
    }
    let (index, rest) = within(next, usual, (at - place).max(0.0));
    if index < count {
        (index, rest)
    } else {
        (count - 1, 0.0)
    }
}

/// The cell at a place, and how far the place is from its corner.
pub(crate) fn marker_at(sheet: &Worksheet, digit: DigitWidth, x: f64, y: f64) -> Marker {
    let width = |size: f64| digit.column_pixels(size) * 0.75;
    let usual = if sheet.columns.is_hidden_by_default { 0.0 } else { width(sheet.columns.default_size) };
    let (column, column_offset) = index_at(&sheet.columns, MAX_COLUMNS, usual, width, x);
    let usual = if sheet.rows.is_hidden_by_default { 0.0 } else { sheet.rows.default_size };
    let (row, row_offset) = index_at(&sheet.rows, MAX_ROWS, usual, |size| size, y);
    let emu = |points: f64| (points * EMU_PER_POINT).round() as i64;
    Marker { cell: CellRef::new(row, column), column_offset: emu(column_offset), row_offset: emu(row_offset) }
}

fn corner_of(sheet: &Worksheet, digit: DigitWidth, marker: Marker) -> (f64, f64) {
    let CellRef { row, column } = marker.cell;
    // A place does not go beyond its cell, which can be smaller now.
    let within = |offset: i64, size: f64| (offset as f64 / EMU_PER_POINT).clamp(0.0, size);
    let x =
        column_points(sheet, digit, 0, column) + within(marker.column_offset, column_points(sheet, digit, column, column + 1));
    let y = row_points(sheet, 0, row) + within(marker.row_offset, row_points(sheet, row, row + 1));
    (x, y)
}

/// Where a drawing is.
pub(crate) fn area_of(sheet: &Worksheet, digit: DigitWidth, anchor: &Anchor) -> Area {
    let points = |emu: i64| emu as f64 / EMU_PER_POINT;
    match *anchor {
        Anchor::TwoCells { from, to, .. } => {
            let ((left, top), (right, bottom)) = (corner_of(sheet, digit, from), corner_of(sheet, digit, to));
            Area::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
        }
        Anchor::OneCell { from, width, height } => {
            let (left, top) = corner_of(sheet, digit, from);
            Area::new(left, top, points(width), points(height))
        }
        Anchor::Absolute { x, y, width, height } => Area::new(points(x), points(y), points(width), points(height)),
    }
}

/// The anchor of a place, of the same kind as another one.
pub(crate) fn anchor_at(sheet: &Worksheet, digit: DigitWidth, like: &Anchor, area: Area) -> Anchor {
    let rect = area.to_emu();
    match like {
        Anchor::TwoCells { behavior, .. } => Anchor::TwoCells {
            from: marker_at(sheet, digit, area.left, area.top),
            to: marker_at(sheet, digit, area.right(), area.bottom()),
            behavior: *behavior,
        },
        Anchor::OneCell { .. } => {
            Anchor::OneCell { from: marker_at(sheet, digit, area.left, area.top), width: rect.width, height: rect.height }
        }
        Anchor::Absolute { .. } => Anchor::Absolute { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
    }
}

/// The anchor of something new.
pub(crate) fn new_anchor(sheet: &Worksheet, digit: DigitWidth, area: Area) -> Anchor {
    anchor_at(sheet, digit, &Anchor::between_cells(AnchorBehavior::MoveAndSize), area)
}

/// The size that an image says it has, in points. `None` for what is not known.
pub(crate) fn image_size(data: &[u8]) -> Option<(f64, f64)> {
    let big = |at: usize, length: usize| -> Option<u32> {
        Some(data.get(at..at + length)?.iter().fold(0, |value, byte| value << 8 | u32::from(*byte)))
    };
    let small = |at: usize, length: usize| -> Option<u32> {
        Some(data.get(at..at + length)?.iter().rev().fold(0, |value, byte| value << 8 | u32::from(*byte)))
    };
    let points = |pixels: u32, per_inch: f64| f64::from(pixels) * 72.0 / per_inch;
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let (width, height) = (big(16, 4)?, big(20, 4)?);
        let (mut at, mut resolution) = (8, (96.0, 96.0));
        while let Some(length) = big(at, 4) {
            match data.get(at + 4..at + 8)? {
                b"pHYs" if data.get(at + 16) == Some(&1) => {
                    let per_inch = |at| big(at, 4).filter(|dots| *dots > 0).map(|dots| f64::from(dots) * 0.0254);
                    resolution = (per_inch(at + 8)?, per_inch(at + 12)?);
                }
                b"IDAT" | b"IEND" => break,
                _ => {}
            }
            at = at.checked_add(length as usize)?.checked_add(12)?;
        }
        return Some((points(width, resolution.0), points(height, resolution.1)));
    }
    if data.starts_with(b"GIF8") {
        return Some((points(small(6, 2)?, 96.0), points(small(8, 2)?, 96.0)));
    }
    if data.starts_with(b"BM") {
        return Some((points(small(18, 4)?, 96.0), points((small(22, 4)? as i32).unsigned_abs(), 96.0)));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let (mut at, mut resolution) = (2, 96.0);
        loop {
            let (marker, length) = (*data.get(at + 1)?, big(at + 2, 2)? as usize);
            match marker {
                0xE0 if data.get(at + 4..at + 9) == Some(b"JFIF\0") => match (data.get(at + 11), big(at + 12, 2)?) {
                    (Some(1), dots) if dots > 1 => resolution = f64::from(dots),
                    (Some(2), dots) if dots > 1 => resolution = f64::from(dots) * 2.54,
                    _ => {}
                },
                0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                    return Some((points(big(at + 7, 2)?, resolution), points(big(at + 5, 2)?, resolution)));
                }
                _ => {}
            }
            at += 2 + length;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_follow_the_sizes_of_rows_and_columns() {
        let (mut sheet, digit) = (Worksheet::new(ferroui_spreadsheet_core::SheetId(1), "Sheet1"), DigitWidth::default());
        let rows = std::sync::Arc::make_mut(&mut sheet.rows);
        rows.change(2, 3, |entry| entry.size = Some(30.0));
        rows.change(5, 5, |entry| entry.is_hidden = true);
        let usual = sheet.rows.default_size;
        for (y, row, rest) in [
            (0.0, 0, 0.0),
            (usual, 1, 0.0),
            (usual * 2.0 + 31.0, 3, 1.0),
            (usual * 3.0 + 60.0, 6, 0.0),
            (usual * 3.0 + 62.0, 6, 2.0),
            (1e12, MAX_ROWS - 1, 0.0),
        ] {
            let marker = marker_at(&sheet, digit, 0.0, y);
            assert_eq!((marker.cell.row, marker.row_offset), (row, (rest * EMU_PER_POINT) as i64), "{y}");
        }
        let area = Area::new(70.5, 33.25, 120.0, 90.0);
        let back = area_of(&sheet, digit, &new_anchor(&sheet, digit, area));
        for (one, other) in [(area.left, back.left), (area.top, back.top), (area.width, back.width), (area.height, back.height)] {
            assert!((one - other).abs() < 1e-3, "{area:?} {back:?}");
        }
    }
}
