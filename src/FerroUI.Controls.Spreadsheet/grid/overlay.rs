//! What lies over the cells in the coordinates of the control: the handles of drawings, the button of
//! a list, and the line of a row or column that gets another size.

use super::drawings::{DrawingFrame, HANDLES};
use super::pointer::Drag;
use super::SpreadsheetGrid;
use crate::util::dashed_pen;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{DrawingContext, FlowDirection, FormattedText, IPen, Typeface};
use ferroui_base::utilities::current_locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect, Ref, StyledElementImpl, VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::RefCell;
use std::rc::Rc;

/// The colors of the handles, which are the same over every worksheet.
pub(super) const OUTLINE: u32 = 0xFF7A_7A7A;
pub(super) const HANDLE: u32 = 0xFFFF_FFFF;
/// The radius of a handle.
const RADIUS: f64 = 4.5;

/// Draws the handles of a [`SpreadsheetGrid`].
#[repr(C)]
pub struct GridOverlay {
    base: Control,
    grid: RefCell<Option<WeakRef<SpreadsheetGrid>>>,
}

ferro_class!(GridOverlay: Control);
ferroui_base::ferro_class_info!(GridOverlay { new: GridOverlay::new });
ferro_impl_classes!(GridOverlay: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(GridOverlay: InputElementImpl);

impl VisualImpl for GridOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        let grid = this.grid.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(grid) = grid {
            grid.draw_overlay(context);
        }
    }
}

impl GridOverlay {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), grid: RefCell::default() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    pub(super) fn set_grid(&self, grid: &SpreadsheetGrid) {
        *self.grid.borrow_mut() = Some(grid.to_ref().downgrade());
    }
}

fn outline(context: &mut DrawingContext, frame: &DrawingFrame, pen: &Rc<dyn IPen>) {
    let corners = frame.corners();
    for (at, corner) in corners.iter().enumerate() {
        context.draw_line(pen, *corner, corners[(at + 1) % 4]);
    }
}

impl SpreadsheetGrid {
    fn draw_overlay(&self, context: &mut DrawingContext) {
        let accent = self.accent();
        let Some(view) = self.layout() else { return };
        let unit = view.unit();
        let (left, top) = (view.headings.0 as f64 * unit, view.headings.1 as f64 * unit);
        let size = self.bounds().size();
        let (width, height) = ((size.width - left).max(0.0), (size.height - top).max(0.0));
        let x = if view.sheet.is_mirrored { 0.0 } else { left };
        let clip = context.push_clip(Rect::new(x, top, width, height));
        self.draw_arrows(context);
        self.draw_circles(context);
        let handles = crate::util::brush(HANDLE);
        for id in self.selected_drawings() {
            let Some(frame) = self.frame_of(id) else {
                continue;
            };
            let edge = dashed_pen(OUTLINE, 1.0, &[]);
            outline(context, &frame, &edge);
            if !self.has_handles(id) {
                continue;
            }
            if self.can_turn(id) {
                let handle = frame.turn_handle();
                context.draw_line(&edge, frame.at(0.0, -1.0), handle);
                context.draw_ellipse_at(Some(&handles), Some(&dashed_pen(accent, 1.5, &[])), handle, RADIUS, RADIUS);
            }
            for (across, down) in HANDLES {
                let at = frame.at(f64::from(across), f64::from(down));
                context.draw_ellipse_at(Some(&handles), Some(&edge), at, RADIUS, RADIUS);
            }
        }
        self.draw_chart_part(context, accent);
        self.draw_diagram_node(context, accent);
        self.draw_shape_text(context, accent);
        for frame in self.dragged_frames() {
            outline(context, &frame, &dashed_pen(accent, 1.5, &[3.0, 2.0]));
        }
        if let Some((start, end, is_line)) = self.placed() {
            let pen = dashed_pen(accent, 1.5, &[]);
            if is_line {
                context.draw_line(&pen, start, end);
            } else {
                context.draw_rectangle(None, Some(&pen), Rect::from_points(start, end), 0.0, 0.0, &Default::default());
            }
        }
        if let Drag::Marquee { start, now } = &*self.drag.borrow() {
            let fill = crate::util::brush(accent & 0x00FF_FFFF | 0x2000_0000);
            context.draw_rectangle(
                Some(&fill),
                Some(&dashed_pen(accent, 1.0, &[])),
                Rect::from_points(*start, *now),
                0.0,
                0.0,
                &Default::default(),
            );
        }
        if let Some(place) = self.list_button() {
            self.draw_list_button(context, place);
        }
        self.draw_problem_button(context);
        context.pop(clip);
        self.draw_resized(context);
        self.draw_page_line(context);
        self.draw_tip(context);
    }

    fn draw_list_button(&self, context: &mut DrawingContext, place: Rect) {
        let colors = self.colors.get();
        let (back, line) = (crate::util::brush(colors.heading), dashed_pen(colors.heading_ink, 1.0, &[]));
        let inner = Rect::new(place.x + 0.5, place.y + 0.5, (place.width - 1.0).max(1.0), (place.height - 1.0).max(1.0));
        context.draw_rectangle(Some(&back), Some(&line), inner, 2.0, 2.0, &Default::default());
        let (center, reach) = (inner.center(), (inner.width * 0.2).max(2.0));
        let pen = dashed_pen(colors.heading_ink, 1.5, &[]);
        context.draw_line(
            &pen,
            Point::new(center.x - reach, center.y - reach / 2.0),
            Point::new(center.x, center.y + reach / 2.0),
        );
        context.draw_line(
            &pen,
            Point::new(center.x, center.y + reach / 2.0),
            Point::new(center.x + reach, center.y - reach / 2.0),
        );
    }

    /// The line where a row or a column will end.
    fn draw_resized(&self, context: &mut DrawingContext) {
        let Drag::Resize { is_rows, index, now, .. } = &*self.drag.borrow() else {
            return;
        };
        let Some(view) = self.layout() else { return };
        let (unit, size) = (view.unit(), self.bounds().size());
        let pen = dashed_pen(self.accent(), 1.0, &[2.0, 2.0]);
        if *is_rows {
            let place = view.place(ferroui_spreadsheet_core::RangeRef::rows(*index, *index));
            let y = (place.y + f64::from(*now) * unit).round() - 0.5;
            context.draw_line(&pen, Point::new(0.0, y), Point::new(size.width, y));
        } else {
            let place = view.place(ferroui_spreadsheet_core::RangeRef::columns(*index, *index));
            let wide = f64::from(*now) * unit;
            let x = if view.sheet.is_mirrored { place.right() - wide } else { place.x + wide };
            let x = x.round() - 0.5;
            context.draw_line(&pen, Point::new(x, 0.0), Point::new(x, size.height));
        }
    }

    /// The line between pages while it is moved.
    fn draw_page_line(&self, context: &mut DrawingContext) {
        let Drag::Page { edge, to, .. } = &*self.drag.borrow() else {
            return;
        };
        let Some(view) = self.layout() else { return };
        let (unit, size) = (view.unit(), self.bounds().size());
        let pen = dashed_pen(self.colors.get().page_line, 3.0, &[]);
        let (left, top) = (view.headings.0 as f64 * unit, view.headings.1 as f64 * unit);
        if edge.is_rows() {
            let y = view.place(ferroui_spreadsheet_core::RangeRef::rows(*to, *to)).y;
            context.draw_line(&pen, Point::new(0.0, y.max(top)), Point::new(size.width, y.max(top)));
        } else {
            let place = view.place(ferroui_spreadsheet_core::RangeRef::columns(*to, *to));
            let x = if view.sheet.is_mirrored { place.right().min(size.width - left) } else { place.x.max(left) };
            context.draw_line(&pen, Point::new(x, top), Point::new(x, size.height));
        }
    }

    /// The size or the cells of a drag, beside the pointer.
    fn draw_tip(&self, context: &mut DrawingContext) {
        let (Some(at), Some(text)) = (self.pointer.get(), self.drag_text()) else {
            return;
        };
        let typeface = Typeface::default();
        let text = FormattedText::new(
            &text,
            current_locale(),
            FlowDirection::LeftToRight,
            typeface,
            12.0,
            Some(crate::util::brush(0xFF20_2020)),
        );
        let (width, height) = (text.width() + 12.0, text.height() + 6.0);
        let size = self.bounds().size();
        let x = (at.x + 14.0).min(size.width - width - 1.0).max(1.0);
        let y = if at.y < height + 16.0 { at.y + 18.0 } else { at.y - height - 10.0 };
        let place = Rect::new(x.round() + 0.5, y.round() + 0.5, width.round(), height.round());
        context.draw_rectangle(
            Some(&crate::util::brush(0xFFFF_FFFF)),
            Some(&dashed_pen(0xFFB0_B0B0, 1.0, &[])),
            place,
            3.0,
            3.0,
            &Default::default(),
        );
        context.draw_text(&text, Point::new(place.x + 6.0, place.y + 3.0));
    }

    fn drag_text(&self) -> Option<String> {
        let layout = self.sheet_layout()?;
        Some(match &*self.drag.borrow() {
            Drag::Resize { is_rows, now, .. } => {
                let pixels = (f64::from(*now) / layout.scale.pixels()).round();
                if *is_rows {
                    format!("Height: {:.2} ({pixels} pixels)", pixels / ferroui_spreadsheet_rendering::PIXELS_PER_POINT)
                } else {
                    let width = layout.scale.shown_width(layout.scale.column_width(pixels));
                    format!("Width: {width:.2} ({pixels} pixels)")
                }
            }
            Drag::Move { source, target, .. } if source != target => target.to_string(),
            Drag::Fill { source, target, is_moved: true } if source != target => self.fill_text(*source, *target)?,
            Drag::Select { .. } => {
                let range = *self.session()?.selection().last()?;
                if range.is_single_cell() {
                    return None;
                }
                let (rows, columns) = (range.row_count(), range.column_count());
                if range.is_whole_rows() {
                    format!("{rows}R")
                } else if range.is_whole_columns() {
                    format!("{columns}C")
                } else {
                    format!("{rows}R x {columns}C")
                }
            }
            _ => return None,
        })
    }

    /// What the last of the filled cells will have.
    fn fill_text(
        &self,
        source: ferroui_spreadsheet_core::RangeRef,
        target: ferroui_spreadsheet_core::RangeRef,
    ) -> Option<String> {
        let session = self.session()?;
        if source.contains_range(&target) || source.cell_count() > 1000 {
            return None;
        }
        let sheet = session.active_sheet();
        // The cell that is farthest away.
        let corner = if target.start == source.start { target.end } else { target.start };
        let count = target.cell_count();
        if count > 20_000 {
            return None;
        }
        let mut trial = session.workbook();
        trial.fill(sheet, source, target, ferroui_spreadsheet_core::edit::FillMode::Auto).ok()?;
        let has_formula = trial.sheet(sheet)?.cells.formula(corner).is_some();
        Some(trial.shown_text(sheet, corner)).filter(|text| !has_formula && !text.is_empty())
    }
}
