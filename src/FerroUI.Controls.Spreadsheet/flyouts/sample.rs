//! The pictures of the galleries: small worksheets, shapes and charts, painted by what paints the
//! worksheet itself.

use crate::session::SpreadsheetSession;
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions, RenderTargetBitmap};
use ferroui_base::media::{Color, DrawingContext, GlyphRun, GlyphTypeface, IBrush, IPen, PushedState};
use ferroui_base::platform::{render_interface, IGeometryImpl, IPlatformRenderInterface};
use ferroui_base::{Matrix, PixelSize, Point, Rect, Size};
use ferroui_controls_office::{chart_tile, DrawTile, SceneTarget, Tile};
use ferroui_drawingml::drawing::{ImmediateTarget, Scene};
use ferroui_drawingml::fill::RelativeInsets;
use ferroui_drawingml::picture::PictureFill;
use ferroui_drawingml::properties::{Geometry, ShapeProperties};
use ferroui_openxml::Ns;
use ferroui_openxml_charts::ChartSpace;
use ferroui_openxml_diagram::Diagram;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_spreadsheet_core::conditional::Looks;
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent};
use ferroui_spreadsheet_core::worksheet::AxisEntry;
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_rendering::{
    Cache, Canvas, Colors, DrawingInput, DrawingLayer, PageOptions, Pages, PaintOptions, PrintedSheet, SceneCanvas, SheetLayout,
    SheetPainter, PIXELS_PER_POINT,
};
use ferroui_spreadsheet_xlsx::{DrawingObject, EmbeddedPart, PartContent, RelatedPart, RelatedTarget, Source};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A tile with the first page of a workbook, which is made when the tile is first seen: for a gallery
/// of templates. One without anything on it shows its empty cells.
pub fn workbook_tile(session: &SpreadsheetSession, name: impl Into<String>, make: impl Fn() -> Workbook + 'static) -> Tile {
    let (text, known) = (Rc::clone(session.text_context()), OnceCell::<(Rc<Scene>, Size)>::new());
    let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let (scene, size) = known.get_or_init(|| {
            let (render, workbook) = (render_interface(), make());
            let printed = PrintedSheet::new(workbook.active_sheet);
            let drawings = DrawingLayer::new(&Source::default());
            let (environment, options) = (CalculationEnvironment::default(), PageOptions::default());
            let pages = Pages::new(Rc::clone(&render), Rc::clone(&text), drawings, workbook, environment, &[printed], options);
            let mut canvas = SceneCanvas::new(&*render);
            pages.draw(0, &mut canvas);
            let size = pages.page(0).map_or(EMPTY_PAGE, |page| page.size);
            if pages.count() == 0 {
                draw_empty_cells(&mut canvas);
            }
            (Rc::new(canvas.finish()), size)
        });
        let scale = (area.width / size.width).min(area.height / size.height);
        let (width, height) = (size.width * scale, size.height * scale);
        let place = Rect::new(area.x + (area.width - width) / 2.0, area.y + (area.height - height) / 2.0, width, height);
        let (paper, edge) = (crate::util::brush(Colors::default().paper), crate::util::pen(0x6080_8080, 1.0));
        context.draw_rectangle(Some(&paper), Some(&edge), place.inflate(-0.5), 2.0, 2.0, &Default::default());
        let clip = context.push_clip(place.inflate(-1.0));
        let state = context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(place.x, place.y));
        scene.draw(&mut SceneTarget::new(context));
        context.pop(state);
        context.pop(clip);
    });
    Tile { name: name.into(), draw }
}

/// The page of a workbook that has nothing to print, in pixels.
const EMPTY_PAGE: Size = Size { width: 816.0, height: 1_056.0 };

fn draw_empty_cells(canvas: &mut dyn Canvas) {
    let (column, row) = (136.0, 44.0);
    let ground = crate::util::brush(0xFFF3_F3F3);
    canvas.fill(&ground, Rect::new(0.0, 0.0, EMPTY_PAGE.width, row));
    canvas.fill(&ground, Rect::new(0.0, 0.0, column / 2.0, EMPTY_PAGE.height));
    let line = crate::util::brush(0xFFD0_D0D0);
    for index in 0..7 {
        let x = column / 2.0 + f64::from(index) * column;
        canvas.fill(&line, Rect::new(x, 0.0, 4.0, EMPTY_PAGE.height));
    }
    for index in 1..25 {
        canvas.fill(&line, Rect::new(0.0, f64::from(index) * row, EMPTY_PAGE.width, 4.0));
    }
}

/// Draws cells into a control.
struct ContextCanvas<'a, 'b> {
    context: &'a mut DrawingContext<'b>,
    render: &'a dyn IPlatformRenderInterface,
    pushed: Vec<PushedState>,
}

impl Canvas for ContextCanvas<'_, '_> {
    fn fill(&mut self, brush: &Rc<dyn IBrush>, area: Rect) {
        self.context.draw_rectangle(Some(brush), None, area, 0.0, 0.0, &Default::default());
    }

    fn line(&mut self, pen: &Rc<dyn IPen>, from: Point, to: Point) {
        self.context.draw_line(pen, from, to);
    }

    fn geometry(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, geometry: &Arc<dyn IGeometryImpl>) {
        self.context.draw_geometry_impl(brush, pen, geometry);
    }

    fn glyphs(&mut self, brush: &Rc<dyn IBrush>, typeface: &Rc<GlyphTypeface>, size: f64, origin: Point, glyphs: &[GlyphInfo]) {
        let run = self.render.create_glyph_run(typeface, size, glyphs, origin);
        self.context.draw_glyph_run(Some(brush), &GlyphRun::from_platform_impl(run));
    }

    fn scene(&mut self, scene: &Scene) {
        scene.draw(&mut SceneTarget::new(self.context));
    }

    fn push_clip(&mut self, area: Rect) {
        self.pushed.push(self.context.push_clip(area));
    }

    fn push_transform(&mut self, matrix: Matrix) {
        self.pushed.push(self.context.push_transform(matrix));
    }

    fn pop(&mut self) {
        if let Some(state) = self.pushed.pop() {
            self.context.pop(state);
        }
    }
}

fn new_cache(session: &SpreadsheetSession) -> Cache {
    Cache::new(render_interface(), Rc::clone(session.text_context()), Colors::default())
}

/// The form of the pictures of cells: their size, and how many columns and rows each has.
#[derive(Clone, Copy)]
pub(super) struct Form {
    pub size: (f64, f64),
    pub columns: u32,
    pub rows: u32,
}

/// The height of the rows between the samples, in pixels.
const BETWEEN: f64 = 4.0;

type Fill = Box<dyn Fn(&mut Workbook, SheetId)>;

/// Pictures of cells. All of them are in one small workbook, one below the other, which is made when
/// the first is drawn: it has the theme and the styles of the workbook that is edited.
pub(super) struct CellSamples {
    cache: Cache,
    form: Form,
    count: usize,
    like: Workbook,
    fill: Fill,
    made: OnceCell<(Workbook, SheetLayout)>,
}

impl CellSamples {
    pub fn new(
        session: &SpreadsheetSession,
        form: Form,
        count: usize,
        fill: impl Fn(&mut Workbook, SheetId, usize, RangeRef) + 'static,
    ) -> Rc<Self> {
        let mut like = Workbook::default();
        session.read_workbook(|workbook| {
            like.styles = workbook.styles.clone();
            like.palette = workbook.palette.clone();
            like.theme_fonts = workbook.theme_fonts.clone();
            like.table_styles = workbook.table_styles.clone();
        });
        let all =
            move |workbook: &mut Workbook, sheet| (0..count).for_each(|index| fill(workbook, sheet, index, form.range(index)));
        Rc::new(Self { cache: new_cache(session), form, count, like, fill: Box::new(all), made: OnceCell::new() })
    }

    fn made(&self) -> Option<&(Workbook, SheetLayout)> {
        let scale = self.cache.scale(&self.like, 1.0, 1.0);
        if self.made.get().is_none() {
            let mut workbook = self.like.clone();
            let id = workbook.active()?.id;
            let sheet = workbook.sheet_mut(id)?;
            let (width, height) = (self.form.size.0 / f64::from(self.form.columns), self.form.size.1 / f64::from(self.form.rows));
            sheet.view.show_grid_lines = false;
            Arc::make_mut(&mut sheet.rows).default_size = height / PIXELS_PER_POINT;
            Arc::make_mut(&mut sheet.columns).set(
                0,
                self.form.columns,
                AxisEntry { size: Some(scale.column_width(width)), ..AxisEntry::default() },
            );
            let between = AxisEntry { size: Some(BETWEEN / PIXELS_PER_POINT), ..AxisEntry::default() };
            for index in 0..=self.count {
                let row = self.form.range(index).start.row - 1;
                Arc::make_mut(&mut sheet.rows).set(row, row, between);
            }
            (self.fill)(&mut workbook, id);
            let layout = SheetLayout::new(workbook.sheet(id)?, scale);
            // Nothing else fills it: the tiles are drawn on one thread.
            let _ = self.made.set((workbook, layout));
        }
        self.made.get()
    }

    fn draw(&self, index: usize, context: &mut DrawingContext, area: Rect) {
        let Some((workbook, layout)) = self.made() else { return };
        let Some(sheet) = workbook.active() else { return };
        self.cache.scale(workbook, 1.0, 1.0);
        let looks = Looks::new(workbook, &CalculationEnvironment::default(), sheet.id);
        let options = PaintOptions::default();
        let (left, top) = (
            ((area.x + (area.width - self.form.size.0) / 2.0).round()),
            (area.y + (area.height - self.form.size.1) / 2.0).round(),
        );
        let clip = context.push_clip(Rect::new(left, top, self.form.size.0, self.form.size.1).inflate(1.0));
        let place = context.push_transform(Matrix::create_translation(left, top));
        let paper = Rect::new(0.0, 0.0, self.form.size.0, self.form.size.1);
        context.draw_rectangle(Some(&crate::util::brush(Colors::default().paper)), None, paper, 0.0, 0.0, &Default::default());
        let render = render_interface();
        // The lines around the cells belong to those beside them as well.
        let own = self.form.range(index);
        let seen = RangeRef::new(CellRef::new(own.start.row - 1, 0), CellRef::new(own.end.row + 1, self.form.columns));
        let moved = context.push_transform(Matrix::create_translation(0.0, -BETWEEN));
        let mut canvas = ContextCanvas { context, render: &*render, pushed: Vec::new() };
        SheetPainter::new(&self.cache, workbook, sheet, layout, &looks).with_options(options).paint(seen, &mut canvas);
        context.pop(moved);
        context.pop(place);
        context.pop(clip);
    }

    pub fn tile(self: &Rc<Self>, index: usize) -> DrawTile {
        let samples = Rc::clone(self);
        Rc::new(move |context: &mut DrawingContext, area: Rect| samples.draw(index, context, area))
    }
}

impl Form {
    fn range(self, index: usize) -> RangeRef {
        // A narrow row between them keeps their lines apart.
        let first = index as u32 * (self.rows + 1) + 1;
        RangeRef::new(CellRef::new(first, 0), CellRef::new(first + self.rows - 1, self.columns - 1))
    }
}

/// An object that is nowhere on a worksheet yet.
pub(super) fn drawing_of(object: DrawingObject, id: u32) -> Drawing {
    let anchor = Anchor::between_cells(AnchorBehavior::MoveAndSize);
    Drawing { id, ..Drawing::new("", anchor, DrawingContent::Other(Arc::new(object))) }
}

/// The longer side of the copy of a picture for tiles, in pixels.
const SMALL: f64 = 200.0;

fn png_of(scene: &Scene, size: Size) -> Option<Vec<u8>> {
    let pixels = |length: f64| length.round().max(1.0) as i32;
    let bitmap = RenderTargetBitmap::new(PixelSize::new(pixels(size.width), pixels(size.height)));
    {
        let mut context = bitmap.create_platform_drawing_context(true);
        context.clear(Color::from_argb(0, 255, 255, 255));
        scene.draw(&mut ImmediateTarget::new(&mut *context));
        context.dispose();
    }
    let mut data = Vec::new();
    bitmap.save(&mut data, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())).ok()?;
    Some(data)
}

/// Pictures of drawings with the theme of the workbook. Each is painted when it is first seen.
pub(super) struct DrawingSamples {
    cache: Cache,
    layer: RefCell<DrawingLayer>,
    workbook: Workbook,
    environment: CalculationEnvironment,
}

impl DrawingSamples {
    pub fn new(session: &SpreadsheetSession) -> Rc<Self> {
        let workbook = session.workbook();
        let mut layer = DrawingLayer::new(&session.source());
        layer.follow(None, &workbook);
        let (cache, environment) = (new_cache(session), session.environment());
        Rc::new(Self { cache, layer: RefCell::new(layer), workbook, environment })
    }

    fn scene(&self, drawing: &Drawing, size: Size) -> Rc<Scene> {
        let Self { workbook, environment, .. } = self;
        let input = DrawingInput { workbook, environment, sheet: workbook.active_sheet };
        self.cache.scale(workbook, 1.0, 1.0);
        self.layer.borrow_mut().paint(&self.cache, input, drawing, size).scene.clone()
    }

    /// A tile with a drawing that is `scale` times as large as it is seen, in a frame of `margin`.
    /// `has_ground` puts it on the color of the cells.
    pub fn tile(self: &Rc<Self>, drawing: Drawing, scale: f64, margin: f64, has_ground: bool) -> DrawTile {
        self.fitted(drawing, None, scale, margin, has_ground)
    }

    /// A tile with a picture, whose sides have the relation `aspect`.
    pub fn picture(self: &Rc<Self>, drawing: Drawing, aspect: f64, scale: f64, margin: f64) -> DrawTile {
        self.fitted(drawing, Some(aspect), scale, margin, false)
    }

    fn fitted(self: &Rc<Self>, drawing: Drawing, aspect: Option<f64>, scale: f64, margin: f64, has_ground: bool) -> DrawTile {
        let samples = Rc::clone(self);
        let scene: OnceCell<Rc<Scene>> = OnceCell::new();
        Rc::new(move |context: &mut DrawingContext, area: Rect| {
            let mut inner = area.inflate(-margin);
            if inner.width <= 0.0 || inner.height <= 0.0 {
                return;
            }
            if let Some(aspect) = aspect.filter(|aspect| *aspect > 0.0) {
                let width = inner.width.min(inner.height * aspect);
                let height = width / aspect;
                let (left, top) = (inner.x + (inner.width - width) / 2.0, inner.y + (inner.height - height) / 2.0);
                inner = Rect::new(left, top, width, height);
            }
            let scene = scene.get_or_init(|| samples.scene(&drawing, Size::new(inner.width * scale, inner.height * scale)));
            if has_ground {
                let ground = crate::util::brush(Colors::default().paper);
                context.draw_rectangle(Some(&ground), None, area.inflate(-1.0), 2.0, 2.0, &Default::default());
            }
            let place = Matrix::create_scale(1.0 / scale, 1.0 / scale) * Matrix::create_translation(inner.x, inner.y);
            let clip = context.push_clip(area);
            let state = context.push_transform(place);
            scene.draw(&mut SceneTarget::new(context));
            context.pop(state);
            context.pop(clip);
        })
    }

    /// The same picture with fewer pixels, for tiles.
    pub fn small_copy(&self, picture: &DrawingObject, aspect: f64) -> DrawingObject {
        let plain = picture.with_changes(|element| {
            if let Some(properties) = element.child_mut(Ns::XDR, "spPr") {
                *properties =
                    ShapeProperties { geometry: Some(Geometry::rectangle()), ..Default::default() }.write(Ns::XDR, "spPr");
            }
            if let Some(fill) = element.child_mut(Ns::XDR, "blipFill") {
                let mut read = PictureFill::read(fill);
                (read.blip.effects, read.crop) = (Vec::new(), RelativeInsets::ZERO);
                *fill = read.write(Ns::XDR);
            }
        });
        let width = SMALL.min(SMALL * aspect).max(1.0);
        let size = Size::new(width, (width / aspect.max(0.01)).clamp(1.0, 4.0 * SMALL));
        let scene = self.scene(&drawing_of(plain, u32::MAX), size);
        let Some(data) = png_of(&scene, size) else { return picture.clone() };
        let data: Arc<[u8]> = data.into();
        let related = picture.related.iter().map(|related| match &related.target {
            RelatedTarget::Part(part) if related.rel_type == ferroui_openxml::rel::IMAGE => {
                let part = EmbeddedPart {
                    content_type: "image/png".into(),
                    content: PartContent::Data(Arc::clone(&data)),
                    ..EmbeddedPart::clone(part)
                };
                RelatedPart { target: RelatedTarget::Part(Arc::new(part)), ..related.clone() }
            }
            _ => related.clone(),
        });
        DrawingObject { related: Arc::new(related.collect()), ..picture.clone() }
    }

    /// A diagram that is not on the worksheet. `related` has the images that it refers to.
    pub fn diagram(&self, diagram: &Diagram, related: &[RelatedPart], size: Size) -> ferroui_drawingml::drawing::Scene {
        self.layer.borrow().paint_diagram(&self.cache, diagram, related, size)
    }

    /// A tile with a chart that is not on the worksheet.
    pub fn chart(self: &Rc<Self>, name: &str, scale: f64, make: impl Fn() -> Option<ChartSpace> + 'static) -> Tile {
        let samples = Rc::clone(self);
        chart_tile(name, scale, move |size| Some(samples.layer.borrow().paint_chart(&samples.cache, &make()?, size)))
    }
}
