//! Cells, charts and other drawings as pictures, for files and for the clipboard.

use crate::session::SpreadsheetSession;
use ferroui_base::media::imaging::{BitmapEncoderOptions, JpegBitmapEncoderOptions, PngBitmapEncoderOptions, RenderTargetBitmap};
use ferroui_base::media::Color;
use ferroui_base::platform::render_interface;
use ferroui_base::{Matrix, PixelSize, Rect, Size};
use ferroui_drawingml::drawing::{ImmediateTarget, Scene};
#[cfg(feature = "macros")]
use ferroui_openxml_charts::ChartDrawing;
use ferroui_spreadsheet_core::conditional::Looks;
use ferroui_spreadsheet_core::{RangeRef, SheetId};
#[cfg(feature = "macros")]
use ferroui_spreadsheet_rendering::Painted;
use ferroui_spreadsheet_rendering::{
    anchor_area, Canvas, Colors, DrawingInput, DrawingLayer, PaintOptions, SceneCanvas, SheetLayout, SheetPainter,
};
use std::rc::Rc;

/// The longest side of a picture, in pixels.
const LONGEST: f64 = 16_384.0;

/// How a picture is written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureFormat {
    Png,
    Jpeg,
}

/// A scene with its size in pixels at 100 %.
pub(crate) struct Snapshot {
    scene: Rc<Scene>,
    size: Size,
    /// The drawing that the picture is of.
    #[cfg(feature = "macros")]
    painted: Option<Rc<Painted>>,
}

fn layout_of(session: &SpreadsheetSession, sheet: SheetId) -> Option<SheetLayout> {
    let scale = session.scale();
    session.read_workbook(|workbook| Some(SheetLayout::new(workbook.sheet(sheet)?, scale)))
}

/// A range without the rows and columns that are beyond all content.
fn seen(session: &SpreadsheetSession, sheet: SheetId, range: RangeRef) -> Option<RangeRef> {
    if !range.is_whole_columns() && !range.is_whole_rows() {
        return Some(range);
    }
    let used = session.read_workbook(|workbook| workbook.sheet(sheet)?.cells.used_range())?;
    range.intersection(&used)
}

impl Snapshot {
    /// A drawing of a worksheet, not turned.
    pub fn of_drawing(session: &SpreadsheetSession, sheet: SheetId, id: u32) -> Option<Self> {
        let (workbook, environment) = (session.workbook(), session.environment());
        let drawing = workbook.sheet(sheet)?.drawings.iter().find(|drawing| drawing.id == id)?;
        let [left, top, right, bottom] = anchor_area(&layout_of(session, sheet)?, &drawing.anchor);
        let size = Size::new((right - left).max(1.0), (bottom - top).max(1.0));
        let mut layer = DrawingLayer::new(&session.source());
        layer.follow(None, &workbook);
        let cache = crate::pictures::cache(session.text_context(), Colors::default());
        cache.scale(&workbook, 1.0, 1.0);
        let painted = layer.paint(&cache, DrawingInput { workbook: &workbook, environment: &environment, sheet }, drawing, size);
        Some(Self {
            scene: painted.scene.clone(),
            size,
            #[cfg(feature = "macros")]
            painted: Some(painted),
        })
    }

    /// Cells of a worksheet with the drawings over them, as they are on the screen.
    pub fn of_cells(session: &SpreadsheetSession, sheet: SheetId, range: RangeRef) -> Option<Self> {
        let range = seen(session, sheet, range)?;
        let (workbook, environment, layout) = (session.workbook(), session.environment(), layout_of(session, sheet)?);
        let worksheet = workbook.sheet(sheet)?;
        let cache = crate::pictures::cache(session.text_context(), Colors::default());
        cache.scale(&workbook, 1.0, 1.0);
        let (x, y) = (layout.columns.start(range.start.column), layout.rows.start(range.start.row));
        let (right, bottom) = (layout.columns.start(range.end.column + 1), layout.rows.start(range.end.row + 1));
        let size = Size::new((right - x) as f64, (bottom - y) as f64);
        if size.width < 1.0 || size.height < 1.0 || size.width > LONGEST || size.height > LONGEST {
            return None;
        }
        let render = render_interface();
        let mut canvas = SceneCanvas::new(&*render);
        canvas.fill(&crate::util::brush(Colors::default().paper), Rect::from_size(size));
        let looks = Looks::new(&workbook, &environment, sheet);
        let options = PaintOptions { grid_lines: worksheet.view.show_grid_lines, edges: (true, true), ..PaintOptions::default() };
        SheetPainter::new(&cache, &workbook, worksheet, &layout, &looks).with_options(options).paint(range, &mut canvas);
        let mut layer = DrawingLayer::new(&session.source());
        layer.follow(None, &workbook);
        for drawing in worksheet.drawings.iter().filter(|drawing| !drawing.is_hidden) {
            let [left, top, right, bottom] = anchor_area(&layout, &drawing.anchor);
            let place = Rect::new(left - x as f64, top - y as f64, (right - left).max(1.0), (bottom - top).max(1.0));
            if !place.intersects(Rect::from_size(size)) {
                continue;
            }
            let input = DrawingInput { workbook: &workbook, environment: &environment, sheet };
            let painted = layer.paint(&cache, input, drawing, place.size());
            let (middle, turn) =
                (place.size() / 2.0, Matrix::create_rotation((f64::from(drawing.rotation) / 60_000.0).to_radians()));
            let about = Matrix::create_translation(-middle.width, -middle.height) * turn;
            canvas.push_transform(about * Matrix::create_translation(place.x + middle.width, place.y + middle.height));
            canvas.scene(&painted.scene);
            canvas.pop();
        }
        Some(Self {
            scene: Rc::new(canvas.finish()),
            size,
            #[cfg(feature = "macros")]
            painted: None,
        })
    }

    /// The chart that the drawing is, with the places of its parts.
    #[cfg(feature = "macros")]
    pub fn chart(&self) -> Option<ChartDrawing> {
        Some(self.painted.as_ref()?.chart.as_ref()?.drawing.clone())
    }

    /// The content of a file with the picture, which is `scale` times as large as on the screen.
    pub fn encoded(&self, format: PictureFormat, scale: f64) -> Option<Vec<u8>> {
        let scale = scale.min(LONGEST / self.size.width).min(LONGEST / self.size.height);
        let pixels = |length: f64| (length * scale).round().max(1.0) as i32;
        let bitmap = RenderTargetBitmap::new(PixelSize::new(pixels(self.size.width), pixels(self.size.height)));
        {
            let mut context = bitmap.create_platform_drawing_context(true);
            // Only a PNG picture can be seen through.
            context.clear(Color::from_argb(if format == PictureFormat::Png { 0 } else { 255 }, 255, 255, 255));
            context.set_transform(Matrix::create_scale(scale, scale));
            self.scene.draw(&mut ImmediateTarget::new(&mut *context));
            context.dispose();
        }
        let options = match format {
            PictureFormat::Png => BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()),
            PictureFormat::Jpeg => BitmapEncoderOptions::Jpeg(JpegBitmapEncoderOptions::default()),
        };
        let mut data = Vec::new();
        bitmap.save(&mut data, &options).ok()?;
        Some(data)
    }
}
