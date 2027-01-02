//! Page recording: the drawing of a page kept once as backend-neutral commands (geometry, text
//! runs with their fonts, images, gradients, clips and opacity), the input of the vector writers.
//! Nothing is rasterized.
//!
//! The recorder is a drawing context core: the page is drawn by the immediate renderer, as a
//! render target bitmap draws a visual, and every call is kept in a tree of groups that mirrors
//! the pushed states (a transform, a clip, an opacity), the shape of PDF's graphics state.

use crate::print_document_source::PrintPage;
use crate::print_ticket::PrintTicket;
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::media::{
    BoxShadows, Color, DrawingContext, FillRule, FontSimulations, Geometry, GeometryPath, GeometryPathSegment,
    GlyphRun, GlyphTypeface, GradientSpreadMethod, IBrush, IEffect, IPen, PenLineCap, PenLineJoin, RenderOptions,
    TextOptions,
};
use ferroui_base::platform::{AlphaFormat, IGeometryImpl, IReadableBitmapImpl, PixelFormats, SharedBitmapImpl};
use ferroui_base::rendering::scene3d::Scene3DSnapshot;
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::rendering::ImmediateRenderer;
use ferroui_base::utilities::RefCounted;
use ferroui_base::{Matrix, Point, Rect, Ref, RoundedRect, Size, Vector};
use std::fmt;
use std::hash::{DefaultHasher, Hasher as _};
use std::rc::Rc;
use std::sync::Arc;

/// The magic number of the cubic approximation of a quarter of a circle.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// A stop of a gradient: its offset and its color, with the opacity of the brush in the alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGradientStop {
    pub offset: f64,
    pub color: Color,
}

/// A brush resolved for one shape: its points are in the coordinates the shape is drawn in, its
/// colors carry the opacity of the brush.
#[derive(Clone, Debug, PartialEq)]
pub enum PageBrush {
    Solid(Color),
    LinearGradient {
        start: Point,
        end: Point,
        stops: Vec<PageGradientStop>,
        spread: GradientSpreadMethod,
    },
    RadialGradient {
        center: Point,
        origin: Point,
        radius_x: f64,
        radius_y: f64,
        stops: Vec<PageGradientStop>,
        spread: GradientSpreadMethod,
    },
}

impl PageBrush {
    /// Whether the brush paints nothing.
    pub fn is_transparent(&self) -> bool {
        match self {
            PageBrush::Solid(color) => color.a == 0,
            PageBrush::LinearGradient { stops, .. } | PageBrush::RadialGradient { stops, .. } => {
                stops.iter().all(|stop| stop.color.a == 0)
            }
        }
    }
}

/// A pen resolved for one shape.
#[derive(Clone, Debug, PartialEq)]
pub struct PagePen {
    pub brush: PageBrush,
    pub thickness: f64,
    pub line_cap: PenLineCap,
    pub line_join: PenLineJoin,
    pub miter_limit: f64,
    /// The dashes and gaps, in multiples of the thickness (as `DashStyle` has them).
    pub dashes: Option<Vec<f64>>,
    /// The offset of the dashes, in multiples of the thickness.
    pub dash_offset: f64,
}

/// The font of a recorded text run: the typeface the text was shaped with. Fonts compare by
/// identity, so a writer embeds each typeface once.
#[derive(Clone)]
pub struct PageFont {
    pub typeface: Rc<GlyphTypeface>,
}

impl PageFont {
    /// The identity of the typeface.
    pub fn id(&self) -> usize {
        Rc::as_ptr(&self.typeface) as usize
    }

    /// The algorithmic emboldening and slanting the text is drawn with.
    pub fn simulations(&self) -> FontSimulations {
        self.typeface.font_simulations()
    }
}

impl PartialEq for PageFont {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.typeface, &other.typeface)
    }
}

impl fmt::Debug for PageFont {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageFont").field("family", &self.typeface.family_name()).finish()
    }
}

/// A glyph of a recorded text run.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGlyph {
    /// The glyph in the font.
    pub id: u16,
    /// The position of the glyph from the origin of the run (on the baseline), in DIPs.
    pub offset: Vector,
    /// The characters the glyph stands for: the text of its cluster on its first glyph, empty
    /// on the others. A writer maps glyphs back to text with it (PDF's ToUnicode).
    pub text: String,
}

/// A recorded text run.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGlyphRun {
    pub font: PageFont,
    /// The size of the font, in DIPs.
    pub em_size: f64,
    /// The origin of the run on its baseline.
    pub origin: Point,
    pub glyphs: Vec<PageGlyph>,
    pub brush: PageBrush,
}

/// The size of an image and a hash of its pixels.
pub(crate) type PageImageKey = (u32, u32, u64);

/// The pixels of a recorded image: RGBA, 8 bits a channel, not premultiplied.
#[derive(Clone, PartialEq)]
pub struct PageImageData {
    pub width: u32,
    pub height: u32,
    pub rgba: Rc<[u8]>,
}

impl PageImageData {
    /// Whether every pixel is opaque.
    pub fn is_opaque(&self) -> bool {
        self.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255)
    }

    /// What a writer knows an image by that it has written: its pixels, not their address. A page
    /// is gone when the next one comes, which can have another image at the same address, or the
    /// same image at another one.
    pub(crate) fn key(&self) -> PageImageKey {
        let mut hasher = DefaultHasher::new();
        hasher.write(&self.rgba);
        (self.width, self.height, hasher.finish())
    }
}

impl fmt::Debug for PageImageData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PageImageData({}x{})", self.width, self.height)
    }
}

/// A clip: the area outside the path is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PageClip {
    pub path: GeometryPath,
}

/// One command of a recorded page.
#[derive(Clone, Debug, PartialEq)]
pub enum PageCommand {
    /// Commands drawn with a state: in the coordinates of `transform` (relative to the group
    /// around), inside `clip` (in those coordinates), at `opacity` as one layer, mixed by `blend`,
    /// through `opacity_mask`.
    Group(PageGroup),
    /// Fills a path.
    Fill { path: GeometryPath, brush: PageBrush },
    /// Strokes a path.
    Stroke { path: GeometryPath, pen: PagePen },
    /// Draws a text run.
    Glyphs(PageGlyphRun),
    /// Draws the part `source_rect` (in pixels) of an image into `dest_rect`.
    Image { image: PageImageData, opacity: f64, source_rect: Rect, dest_rect: Rect },
}

/// A group of commands with the state they are drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGroup {
    pub transform: Matrix,
    pub clip: Option<PageClip>,
    pub opacity: f64,
    /// How its colors are mixed with what is below.
    pub blend: BitmapBlendingMode,
    pub opacity_mask: Option<(PageBrush, Rect)>,
    pub children: Vec<PageCommand>,
}

impl PageGroup {
    fn new() -> Self {
        Self {
            transform: Matrix::IDENTITY,
            clip: None,
            opacity: 1.0,
            blend: BitmapBlendingMode::SourceOver,
            opacity_mask: None,
            children: Vec::new(),
        }
    }

    /// The name that PDF files have for its blending, such as `ColorDodge`. `None` when it only
    /// covers what is below.
    pub fn blend_name(&self) -> Option<&'static str> {
        blend_name(self.blend)
    }
}

/// The recorded drawing of one page.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedPage {
    /// The size of the page, in DIPs.
    pub page_size: Size,
    /// The drawing, in DIPs from the top left of the page.
    pub commands: Vec<PageCommand>,
    /// What could not be recorded as vectors (an effect, a custom drawing, a 3D scene, an image
    /// whose pixels cannot be read), once each: the vector output leaves it out.
    pub unsupported: Vec<&'static str>,
}

impl RecordedPage {
    /// Whether everything drawn was recorded.
    pub fn is_complete(&self) -> bool {
        self.unsupported.is_empty()
    }

    /// Every command, groups included, depth first.
    pub fn walk(&self, visit: &mut dyn FnMut(&PageCommand)) {
        fn walk(commands: &[PageCommand], visit: &mut dyn FnMut(&PageCommand)) {
            for command in commands {
                visit(command);
                if let PageCommand::Group(group) = command {
                    walk(&group.children, visit);
                }
            }
        }
        walk(&self.commands, visit);
    }

    /// The text of the page, run by run, in drawing order: what a reader of the output extracts.
    pub fn text(&self) -> Vec<String> {
        let mut runs = Vec::new();
        self.walk(&mut |command| {
            if let PageCommand::Glyphs(run) = command {
                runs.push(run.glyphs.iter().map(|glyph| glyph.text.as_str()).collect());
            }
        });
        runs
    }
}

/// The transform that places the content of `page` on the page: at its content rectangle,
/// scaled by the ticket's page scaling.
pub fn page_content_transform(page: &PrintPage, ticket: &PrintTicket) -> Matrix {
    let content = page.visual.bounds().size();
    let scale = ticket.page_scaling.scale_for(content, page.content_rect.size());
    Matrix::create_scale(scale, scale) * Matrix::create_translation(page.content_rect.x, page.content_rect.y)
}

/// Draws the content of `page` onto `context`: placed and clipped as the page says.
pub(crate) fn draw_page(context: &mut DrawingContext<'_>, page: &PrintPage, ticket: &PrintTicket) {
    let clip = context.push_clip(page.content_rect);
    let transform = context.push_transform(page_content_transform(page, ticket));
    ImmediateRenderer::render(context, &page.visual);
    context.pop(transform);
    context.pop(clip);
}

/// Records the drawing of `page` for `ticket`.
pub fn record_page(page: &PrintPage, ticket: &PrintTicket) -> RecordedPage {
    let mut recorder = PageRecorder::new();
    {
        let mut context = DrawingContext::new(&mut recorder);
        draw_page(&mut context, page, ticket);
        context.dispose();
    }
    recorder.finish(page.page_size)
}

/// The drawing context core that records: see the module.
pub struct PageRecorder {
    /// The open groups; the first is the page.
    stack: Vec<PageGroup>,
    unsupported: Vec<&'static str>,
}

impl Default for PageRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl PageRecorder {
    /// A recorder of an empty page.
    pub fn new() -> Self {
        Self { stack: vec![PageGroup::new()], unsupported: Vec::new() }
    }

    /// The recorded page: the groups still open are closed.
    pub fn finish(mut self, page_size: Size) -> RecordedPage {
        while self.stack.len() > 1 {
            self.pop_group();
        }
        let page = self.stack.pop().expect("the page group");
        RecordedPage { page_size, commands: page.children, unsupported: self.unsupported }
    }

    fn note_unsupported(&mut self, what: &'static str) {
        if !self.unsupported.contains(&what) {
            self.unsupported.push(what);
        }
    }

    fn current(&mut self) -> &mut PageGroup {
        self.stack.last_mut().expect("the page group is never popped")
    }

    fn push(&mut self, command: PageCommand) {
        self.current().children.push(command);
    }

    fn push_group(&mut self, group: PageGroup) {
        self.stack.push(group);
    }

    fn pop_group(&mut self) {
        if self.stack.len() > 1 {
            let group = self.stack.pop().expect("an open group");
            // An empty group draws nothing.
            if !group.children.is_empty() {
                self.push(PageCommand::Group(group));
            }
        }
    }

    /// Resolves a brush for a shape whose bounds are `bounds`.
    fn brush(&mut self, brush: &dyn IBrush, bounds: Rect) -> Option<PageBrush> {
        let opacity = brush.opacity().clamp(0.0, 1.0);
        let with_opacity = |color: Color| -> Color {
            Color { a: (f64::from(color.a) * opacity).round() as u8, ..color }
        };
        if brush.transform().is_some() {
            self.note_unsupported("brush transform");
        }
        if let Some(solid) = brush.as_solid_color_brush() {
            return Some(PageBrush::Solid(with_opacity(solid.color())));
        }
        if let Some(gradient) = brush.as_gradient_brush() {
            let mut stops: Vec<PageGradientStop> = gradient
                .gradient_stops()
                .iter()
                .map(|stop| PageGradientStop { offset: stop.offset().clamp(0.0, 1.0), color: with_opacity(stop.color()) })
                .collect();
            stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
            if stops.is_empty() {
                return None;
            }
            let spread = gradient.spread_method();
            if let Some(linear) = brush.as_linear_gradient_brush() {
                return Some(PageBrush::LinearGradient {
                    start: linear.start_point().to_pixels_rect(bounds),
                    end: linear.end_point().to_pixels_rect(bounds),
                    stops,
                    spread,
                });
            }
            if let Some(radial) = brush.as_radial_gradient_brush() {
                return Some(PageBrush::RadialGradient {
                    center: radial.center().to_pixels_rect(bounds),
                    origin: radial.gradient_origin().to_pixels_rect(bounds),
                    radius_x: radial.radius_x().to_value(bounds.width),
                    radius_y: radial.radius_y().to_value(bounds.height),
                    stops,
                    spread,
                });
            }
            // A conic gradient: its first color.
            self.note_unsupported("conic gradient");
            return Some(PageBrush::Solid(stops[0].color));
        }
        self.note_unsupported("tile brush");
        None
    }

    fn pen(&mut self, pen: &dyn IPen, bounds: Rect) -> Option<PagePen> {
        if !(pen.thickness() > 0.0) {
            return None;
        }
        let brush = self.brush(&*pen.brush()?, bounds)?;
        let dash_style = pen.dash_style();
        Some(PagePen {
            brush,
            thickness: pen.thickness(),
            line_cap: pen.line_cap(),
            line_join: pen.line_join(),
            miter_limit: pen.miter_limit(),
            dashes: dash_style.as_ref().and_then(|style| style.dashes()).filter(|dashes| !dashes.is_empty()),
            dash_offset: dash_style.as_ref().map_or(0.0, |style| style.offset()),
        })
    }

    fn fill_and_stroke(
        &mut self,
        fill: Option<GeometryPath>,
        stroke: Option<GeometryPath>,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        bounds: Rect,
    ) {
        if let (Some(brush), Some(path)) = (brush, fill) {
            if let Some(brush) = self.brush(&**brush, bounds) {
                if !brush.is_transparent() {
                    self.push(PageCommand::Fill { path, brush });
                }
            }
        }
        if let (Some(pen), Some(path)) = (pen, stroke) {
            if let Some(pen) = self.pen(&**pen, bounds) {
                if !pen.brush.is_transparent() {
                    self.push(PageCommand::Stroke { path, pen });
                }
            }
        }
    }

    fn geometry(&mut self, geometry: &dyn IGeometryImpl, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>) {
        match geometry.try_get_path_data() {
            Some(data) => self.fill_and_stroke(data.fill, data.stroke, brush, pen, geometry.bounds()),
            None => self.note_unsupported("geometry without path data"),
        }
    }
}

/// The path of a rectangle with rounded corners (a plain rectangle when no corner is rounded).
pub fn rounded_rect_path(rect: &RoundedRect) -> GeometryPath {
    let r = rect.rect;
    let (left, top, right, bottom) = (r.x, r.y, r.x + r.width, r.y + r.height);
    let mut segments = Vec::with_capacity(10);
    if !rect.is_rounded() {
        segments.extend([
            GeometryPathSegment::MoveTo(Point::new(left, top)),
            GeometryPathSegment::LineTo(Point::new(right, top)),
            GeometryPathSegment::LineTo(Point::new(right, bottom)),
            GeometryPathSegment::LineTo(Point::new(left, bottom)),
            GeometryPathSegment::Close,
        ]);
        return GeometryPath { fill_rule: FillRule::NonZero, segments };
    }
    let corner = |from: Point, to: Point, at: Point| GeometryPathSegment::CubicTo {
        control1: Point::new(from.x + KAPPA * (at.x - from.x), from.y + KAPPA * (at.y - from.y)),
        control2: Point::new(to.x + KAPPA * (at.x - to.x), to.y + KAPPA * (at.y - to.y)),
        point: to,
    };
    let (tl, tr, br, bl) = (rect.radii_top_left, rect.radii_top_right, rect.radii_bottom_right, rect.radii_bottom_left);
    let start = Point::new(left + tl.x, top);
    segments.push(GeometryPathSegment::MoveTo(start));
    segments.push(GeometryPathSegment::LineTo(Point::new(right - tr.x, top)));
    segments.push(corner(Point::new(right - tr.x, top), Point::new(right, top + tr.y), Point::new(right, top)));
    segments.push(GeometryPathSegment::LineTo(Point::new(right, bottom - br.y)));
    segments.push(corner(Point::new(right, bottom - br.y), Point::new(right - br.x, bottom), Point::new(right, bottom)));
    segments.push(GeometryPathSegment::LineTo(Point::new(left + bl.x, bottom)));
    segments.push(corner(Point::new(left + bl.x, bottom), Point::new(left, bottom - bl.y), Point::new(left, bottom)));
    segments.push(GeometryPathSegment::LineTo(Point::new(left, top + tl.y)));
    segments.push(corner(Point::new(left, top + tl.y), start, Point::new(left, top)));
    segments.push(GeometryPathSegment::Close);
    GeometryPath { fill_rule: FillRule::NonZero, segments }
}

/// The path of the ellipse inside `rect`.
pub fn ellipse_path(rect: Rect) -> GeometryPath {
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    let (cx, cy) = (rect.x + rx, rect.y + ry);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    GeometryPath {
        fill_rule: FillRule::NonZero,
        segments: vec![
            GeometryPathSegment::MoveTo(Point::new(cx + rx, cy)),
            GeometryPathSegment::CubicTo {
                control1: Point::new(cx + rx, cy + ky),
                control2: Point::new(cx + kx, cy + ry),
                point: Point::new(cx, cy + ry),
            },
            GeometryPathSegment::CubicTo {
                control1: Point::new(cx - kx, cy + ry),
                control2: Point::new(cx - rx, cy + ky),
                point: Point::new(cx - rx, cy),
            },
            GeometryPathSegment::CubicTo {
                control1: Point::new(cx - rx, cy - ky),
                control2: Point::new(cx - kx, cy - ry),
                point: Point::new(cx, cy - ry),
            },
            GeometryPathSegment::CubicTo {
                control1: Point::new(cx + kx, cy - ry),
                control2: Point::new(cx + rx, cy - ky),
                point: Point::new(cx + rx, cy),
            },
            GeometryPathSegment::Close,
        ],
    }
}

fn rect_path(rect: Rect) -> GeometryPath {
    rounded_rect_path(&RoundedRect::new(rect, Vector::new(0.0, 0.0), Vector::new(0.0, 0.0), Vector::new(0.0, 0.0), Vector::new(0.0, 0.0)))
}

/// The glyphs of a run with the text of their clusters.
fn page_glyphs(glyph_run: &GlyphRun) -> Vec<PageGlyph> {
    let infos = glyph_run.glyph_infos();
    let infos = infos.borrow();
    let characters = glyph_run.characters();
    let text = characters.span();
    // Clusters are positions in the shaped text; the characters of the run start at the
    // smallest one.
    let base = infos.iter().map(|info| info.glyph_cluster).min().unwrap_or(0);
    let mut clusters: Vec<i32> = infos.iter().map(|info| info.glyph_cluster).collect();
    clusters.sort_unstable();
    clusters.dedup();
    let text_of = |cluster: i32| -> String {
        let index = clusters.binary_search(&cluster).unwrap_or(0);
        let start = (cluster - base).max(0) as usize;
        let end = clusters.get(index + 1).map_or(text.len(), |next| (next - base).max(0) as usize);
        let (start, end) = (start.min(text.len()), end.min(text.len()));
        String::from_utf16_lossy(&text[start..end.max(start)])
    };
    let mut seen = std::collections::HashSet::new();
    let mut x = 0.0;
    let mut glyphs = Vec::with_capacity(infos.len());
    for info in infos.iter() {
        let text = if seen.insert(info.glyph_cluster) { text_of(info.glyph_cluster) } else { String::new() };
        glyphs.push(PageGlyph {
            id: info.glyph_index,
            offset: Vector::new(x + info.glyph_offset.x, info.glyph_offset.y),
            text,
        });
        x += info.glyph_advance;
    }
    glyphs
}

impl ferroui_base::media::IDrawingContextCore for PageRecorder {
    fn draw_line_core(&mut self, pen: &Rc<dyn IPen>, p1: Point, p2: Point) {
        let path = GeometryPath {
            fill_rule: FillRule::NonZero,
            segments: vec![GeometryPathSegment::MoveTo(p1), GeometryPathSegment::LineTo(p2)],
        };
        let bounds = Rect::new(p1.x.min(p2.x), p1.y.min(p2.y), (p2.x - p1.x).abs(), (p2.y - p1.y).abs());
        self.fill_and_stroke(None, Some(path), None, Some(pen), bounds);
    }

    fn draw_geometry_impl_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        self.geometry(&**geometry, brush, pen);
    }

    fn draw_rectangle_core(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        rrect: RoundedRect,
        box_shadows: &BoxShadows,
    ) {
        if box_shadows.count() > 0 {
            self.note_unsupported("box shadow");
        }
        let path = rounded_rect_path(&rrect);
        self.fill_and_stroke(Some(path.clone()), Some(path), brush, pen, rrect.rect);
    }

    fn draw_ellipse_core(&mut self, brush: Option<&Rc<dyn IBrush>>, pen: Option<&Rc<dyn IPen>>, rect: Rect) {
        let path = ellipse_path(rect);
        self.fill_and_stroke(Some(path.clone()), Some(path), brush, pen, rect);
    }

    fn draw_bitmap(&mut self, source: &RefCounted<SharedBitmapImpl>, opacity: f64, source_rect: Rect, dest_rect: Rect) {
        match read_image(&*source.item()) {
            Some(image) => self.push(PageCommand::Image { image, opacity, source_rect, dest_rect }),
            None => self.note_unsupported("image without readable pixels"),
        }
    }

    fn custom(&mut self, _custom: &Arc<dyn ICustomDrawOperation>) {
        self.note_unsupported("custom drawing");
    }

    fn draw_scene_3d_core(&mut self, _scene: &Arc<Scene3DSnapshot>, _bounds: Rect) {
        self.note_unsupported("3D scene");
    }

    fn draw_glyph_run(&mut self, foreground: Option<&Rc<dyn IBrush>>, glyph_run: &Rc<GlyphRun>) {
        let Some(foreground) = foreground else { return };
        let Some(brush) = self.brush(&**foreground, glyph_run.bounds()) else { return };
        if brush.is_transparent() {
            return;
        }
        let run = PageGlyphRun {
            font: PageFont { typeface: glyph_run.glyph_typeface().clone() },
            em_size: glyph_run.font_rendering_em_size(),
            origin: glyph_run.baseline_origin(),
            glyphs: page_glyphs(glyph_run),
            brush,
        };
        self.push(PageCommand::Glyphs(run));
    }

    fn push_clip_core(&mut self, rect: Rect) {
        self.push_group(PageGroup { clip: Some(PageClip { path: rect_path(rect) }), ..PageGroup::new() });
    }

    fn push_rounded_clip_core(&mut self, rect: RoundedRect) {
        self.push_group(PageGroup { clip: Some(PageClip { path: rounded_rect_path(&rect) }), ..PageGroup::new() });
    }

    fn push_geometry_clip_core(&mut self, clip: &Ref<Geometry>) {
        let path = clip.try_get_path_data().and_then(|data| data.fill);
        if path.is_none() {
            self.note_unsupported("geometry clip without path data");
        }
        self.push_group(PageGroup { clip: path.map(|path| PageClip { path }), ..PageGroup::new() });
    }

    fn push_opacity_core(&mut self, opacity: f64) {
        self.push_group(PageGroup { opacity: opacity.clamp(0.0, 1.0), ..PageGroup::new() });
    }

    fn push_opacity_mask_core(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        let mask = self.brush(&**mask, bounds).map(|brush| (brush, bounds));
        self.push_group(PageGroup { opacity_mask: mask, ..PageGroup::new() });
    }

    fn push_transform_core(&mut self, matrix: Matrix) {
        self.push_group(PageGroup { transform: matrix, ..PageGroup::new() });
    }

    fn push_render_options_core(&mut self, _render_options: RenderOptions) {}

    fn push_text_options_core(&mut self, _text_options: TextOptions) {}

    fn push_effect_core(&mut self, _effect: &Rc<dyn IEffect>, _bounds: Rect) {
        self.note_unsupported("effect");
        self.push_group(PageGroup::new());
    }

    fn try_push_compositing_layer_core(&mut self, blend: BitmapBlendingMode, opacity: f64, _bounds: Rect) -> bool {
        let blend = match blend {
            BitmapBlendingMode::Unspecified => BitmapBlendingMode::SourceOver,
            blend if blend == BitmapBlendingMode::SourceOver || blend_name(blend).is_some() => blend,
            _ => return false,
        };
        self.push_group(PageGroup { opacity: opacity.clamp(0.0, 1.0), blend, ..PageGroup::new() });
        true
    }

    fn pop_compositing_layer_core(&mut self) {
        self.pop_group();
    }

    fn pop_clip_core(&mut self) {
        self.pop_group();
    }

    fn pop_geometry_clip_core(&mut self) {
        self.pop_group();
    }

    fn pop_opacity_core(&mut self) {
        self.pop_group();
    }

    fn pop_opacity_mask_core(&mut self) {
        self.pop_group();
    }

    fn pop_transform_core(&mut self) {
        self.pop_group();
    }

    fn pop_render_options_core(&mut self) {}

    fn pop_text_options_core(&mut self) {}

    fn pop_effect_core(&mut self) {
        self.pop_group();
    }

    fn dispose_core(&mut self) {}
}

/// The name that a PDF file has for a way to mix colors. One that only covers what is below, or that
/// changes where there is something, has none.
fn blend_name(blend: BitmapBlendingMode) -> Option<&'static str> {
    Some(match blend {
        BitmapBlendingMode::Screen => "Screen",
        BitmapBlendingMode::Overlay => "Overlay",
        BitmapBlendingMode::Darken => "Darken",
        BitmapBlendingMode::Lighten => "Lighten",
        BitmapBlendingMode::ColorDodge => "ColorDodge",
        BitmapBlendingMode::ColorBurn => "ColorBurn",
        BitmapBlendingMode::HardLight => "HardLight",
        BitmapBlendingMode::SoftLight => "SoftLight",
        BitmapBlendingMode::Difference => "Difference",
        BitmapBlendingMode::Exclusion => "Exclusion",
        BitmapBlendingMode::Multiply => "Multiply",
        BitmapBlendingMode::Hue => "Hue",
        BitmapBlendingMode::Saturation => "Saturation",
        BitmapBlendingMode::Color => "Color",
        BitmapBlendingMode::Luminosity => "Luminosity",
        _ => return None,
    })
}

/// The pixels of a bitmap as RGBA without premultiplied alpha, if the backend can read them.
fn read_image(bitmap: &SharedBitmapImpl) -> Option<PageImageData> {
    picture_of(bitmap.as_readable_bitmap()?)
}

/// The pixels of a bitmap.
pub(crate) fn picture_of(readable: &(impl IReadableBitmapImpl + ?Sized)) -> Option<PageImageData> {
    let framebuffer = readable.lock();
    let size = framebuffer.size();
    let (width, height) = (size.width.max(0) as usize, size.height.max(0) as usize);
    let row_bytes = framebuffer.row_bytes().max(0) as usize;
    let format = framebuffer.format();
    let alpha = framebuffer.alpha_format();
    let bgra = if format == PixelFormats::BGRA8888 {
        true
    } else if format == PixelFormats::RGBA8888 {
        false
    } else {
        framebuffer.dispose();
        return None;
    };
    let mut rgba = vec![0u8; width * height * 4];
    framebuffer.with_data(&mut |data: &mut [u8]| {
        for y in 0..height {
            let Some(row) = data.get(y * row_bytes..y * row_bytes + width * 4) else { return };
            for x in 0..width {
                let pixel = &row[x * 4..x * 4 + 4];
                let (r, g, b, a) = if bgra { (pixel[2], pixel[1], pixel[0], pixel[3]) } else { (pixel[0], pixel[1], pixel[2], pixel[3]) };
                let a = if alpha == AlphaFormat::Opaque { 255 } else { a };
                let unpremultiply = |c: u8| -> u8 {
                    if alpha == AlphaFormat::Premul && a != 0 && a != 255 {
                        ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    } else {
                        c
                    }
                };
                let out = &mut rgba[(y * width + x) * 4..(y * width + x) * 4 + 4];
                out.copy_from_slice(&[unpremultiply(r), unpremultiply(g), unpremultiply(b), a]);
            }
        }
    });
    framebuffer.dispose();
    Some(PageImageData { width: width as u32, height: height as u32, rgba: Rc::from(rgba) })
}
