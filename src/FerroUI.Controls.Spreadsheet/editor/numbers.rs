//! The numbers of what is selected, for the fields of a ribbon.

use super::{EditorStatus, SpreadsheetEditor};

const PIXELS_PER_INCH: f64 = 96.0;
const CENTIMETERS_PER_INCH: f64 = 2.54;

/// A number that an application can show in a field and change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorNumber {
    /// The height of the first selected picture, shape or chart, before it is turned.
    DrawingHeight,
    DrawingWidth,
    /// How far the first selected drawing is turned clockwise, in degrees.
    DrawingRotation,
    /// How many buttons of the selected slicers are beside each other.
    SlicerColumns,
    SlicerButtonHeight,
    SlicerButtonWidth,
    /// How large the worksheet is printed, in percent.
    PrintScale,
}

impl EditorNumber {
    pub const ALL: &'static [Self] = &[
        Self::DrawingHeight,
        Self::DrawingWidth,
        Self::DrawingRotation,
        Self::SlicerColumns,
        Self::SlicerButtonHeight,
        Self::SlicerButtonWidth,
        Self::PrintScale,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DrawingHeight | Self::SlicerButtonHeight => "Height",
            Self::DrawingWidth | Self::SlicerButtonWidth => "Width",
            Self::SlicerColumns => "Columns",
            Self::DrawingRotation => "Rotation",
            Self::PrintScale => "Scale",
        }
    }

    /// The name of its [office icon](ferroui_controls_office::icon_text).
    pub fn icon(self) -> &'static str {
        match self {
            Self::DrawingHeight | Self::SlicerButtonHeight => "RowHeight",
            Self::DrawingWidth | Self::SlicerButtonWidth => "ColumnWidth",
            Self::SlicerColumns => "TextColumns",
            Self::DrawingRotation => "RotateRight",
            Self::PrintScale => "ZoomTo100",
        }
    }

    /// What is written behind the number.
    pub fn unit(self, is_metric: bool) -> &'static str {
        match self {
            Self::DrawingRotation => "°",
            Self::PrintScale => "%",
            Self::SlicerColumns => "",
            _ if is_metric => "cm",
            _ => "\"",
        }
    }

    pub fn step(self, is_metric: bool) -> f64 {
        match self {
            Self::DrawingRotation => 15.0,
            Self::PrintScale => 5.0,
            Self::SlicerColumns => 1.0,
            _ if is_metric => 0.25,
            _ => 0.1,
        }
    }

    pub fn range(self, is_metric: bool) -> (f64, f64) {
        match self {
            Self::DrawingRotation => (-3_600.0, 3_600.0),
            Self::PrintScale => (10.0, 400.0),
            Self::SlicerColumns => (1.0, 20_000.0),
            _ if is_metric => (0.05, 430.0),
            _ => (0.02, 169.0),
        }
    }
}

impl SpreadsheetEditor {
    /// The value of a number for what is selected, in the unit that the editor shows lengths in;
    /// `None` when nothing is selected that has it.
    pub fn number(&self, number: EditorNumber, status: &EditorStatus) -> Option<f64> {
        if number == EditorNumber::PrintScale {
            // Pages that are fitted have the scale that comes out of it.
            return (status.is_worksheet && status.page.fit_to.is_none()).then(|| f64::from(status.page.scale));
        }
        match number {
            EditorNumber::SlicerColumns => return Some(self.slicer_numbers()?[0]),
            EditorNumber::SlicerButtonHeight => return Some(self.slicer_numbers()?[1]),
            EditorNumber::SlicerButtonWidth => return Some(self.slicer_numbers()?[2]),
            _ => {}
        }
        let id = *status.drawings.first().filter(|_| status.is_worksheet)?;
        let frame = self.grid().size_of(id);
        match number {
            EditorNumber::DrawingRotation if !self.grid().can_turn(id) => None,
            EditorNumber::DrawingRotation => self.grid().angle_of(id),
            EditorNumber::DrawingHeight => Some(self.to_shown(frame?.height)),
            _ => Some(self.to_shown(frame?.width)),
        }
    }

    /// The height, the width and the angle of the first selected drawing.
    pub(super) fn drawing_numbers(&self) -> [Option<f64>; 3] {
        let grid = self.grid();
        // A chart sheet gives its chart the size.
        let id = grid.selected_drawings().first().copied().filter(|_| !grid.shows_chart_sheet());
        let Some(id) = id else { return [None; 3] };
        let size = grid.size_of(id);
        let angle = grid.angle_of(id).filter(|_| grid.can_turn(id));
        [size.map(|size| self.to_shown(size.height)), size.map(|size| self.to_shown(size.width)), angle]
    }

    fn per_pixel(&self) -> f64 {
        (if self.is_metric() { CENTIMETERS_PER_INCH } else { 1.0 }) / PIXELS_PER_INCH
    }

    pub(super) fn to_shown(&self, pixels: f64) -> f64 {
        // Cells end at whole pixels, so more decimal places would say nothing.
        (pixels * self.per_pixel() * 100.0).round() / 100.0
    }

    /// Changes a number of what is selected.
    pub fn set_number(&self, number: EditorNumber, value: f64) -> bool {
        let is_known = !self.is_read_only() && value.is_finite() && self.status().is_some();
        if !is_known {
            return false;
        }
        let (least, most) = number.range(self.is_metric());
        let value = value.clamp(least, most);
        if number == EditorNumber::PrintScale {
            return self.set_page(|page| (page.scale, page.fit_to) = (value.round() as u32, None));
        }
        let grid = self.grid();
        if grid.selected_drawings().is_empty() {
            return false;
        }
        let pixels = value / self.per_pixel();
        match number {
            EditorNumber::DrawingHeight | EditorNumber::DrawingWidth => {
                grid.size_drawings(number == EditorNumber::DrawingWidth, pixels);
            }
            EditorNumber::SlicerColumns => return self.set_slicer_columns(value.round() as u32),
            EditorNumber::SlicerButtonHeight => return self.set_slicer_button_height(pixels),
            EditorNumber::SlicerButtonWidth => return self.set_slicer_button_width(pixels),
            EditorNumber::DrawingRotation | EditorNumber::PrintScale => grid.set_drawing_angle(value.rem_euclid(360.0)),
        }
        true
    }
}
