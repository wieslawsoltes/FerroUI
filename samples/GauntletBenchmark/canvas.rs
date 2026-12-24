//! Direct 2D Canvas (`DrawingContext`) rendering benchmarks for comparing ProGPU WebGPU and Skia
//! WebGL2 / Software2D / Metal across every 2D drawing primitive:
//!
//! - `canvas_rects`: thousands of filled & stroked rectangles and rounded rectangles
//! - `canvas_shapes`: ellipses, circles, lines, and thick/translucent strokes under pan/zoom
//! - `canvas_paths`: filled & stroked cubic Bezier `StreamGeometry` vector paths under pan/zoom
//! - `canvas_gradients`: linear and radial multi-stop gradient shapes
//! - `canvas_text`: upright and transformed `FormattedText` labels across sizes & colors
//! - `canvas_rich`: realistic infinite design/diagram canvas (grid, shadowed cards, Bezier
//!   connectors, clipped bitmaps, gradients, opacity badges, text labels, continuous pan & zoom)

use crate::app::{DeviceRoboto, Launch};
use crate::gauntlet::{brush, report_frame_rate, Clock};
use crate::perf_data::{avatar_rgba, AVATAR_COUNT, AVATAR_SIZE, PALETTE_ARGB};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::imaging::WriteableBitmap;
use ferroui_base::media::immutable::{
    ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen, ImmutableRadialGradientBrush,
    ImmutableSolidColorBrush,
};
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, DrawingContext, FlowDirection, FontFamily, FormattedText, Geometry,
    GradientSpreadMethod, IBrush, IImage, IPen, PenLineCap, PenLineJoin, StreamGeometry, Typeface,
};
use ferroui_base::platform::{AlphaFormat, IGeometryContext, PixelFormat};
use ferroui_base::utilities::locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, instantiate, CornerRadius, FerroObjectImpl, Matrix,
    PixelSize, Point, Rect, Ref, RoundedRect, StyledElementImpl, Vector, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use ferroui_controls::{Control, ControlImpl, TopLevel};
use std::cell::Cell;
use std::rc::Rc;

/// Which 2D Canvas rendering workload [`CanvasBenchView`] executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasScenario {
    Rects,
    Shapes,
    Paths,
    Gradients,
    Text,
    Rich,
}

impl CanvasScenario {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "canvas_rects" | "canvas-rects" => Some(Self::Rects),
            "canvas_shapes" | "canvas-shapes" => Some(Self::Shapes),
            "canvas_paths" | "canvas-paths" => Some(Self::Paths),
            "canvas_gradients" | "canvas-gradients" => Some(Self::Gradients),
            "canvas_text" | "canvas-text" => Some(Self::Text),
            "canvas_rich" | "canvas-rich" | "canvas" => Some(Self::Rich),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rects => "canvas_rects",
            Self::Shapes => "canvas_shapes",
            Self::Paths => "canvas_paths",
            Self::Gradients => "canvas_gradients",
            Self::Text => "canvas_text",
            Self::Rich => "canvas_rich",
        }
    }
}

#[inline]
fn argb_color(argb: u32) -> Color {
    Color::from_argb(
        ((argb >> 24) & 0xFF) as u8,
        ((argb >> 16) & 0xFF) as u8,
        ((argb >> 8) & 0xFF) as u8,
        (argb & 0xFF) as u8,
    )
}

#[inline]
fn with_alpha(argb: u32, alpha: u8) -> Color {
    Color::from_argb(
        alpha,
        ((argb >> 16) & 0xFF) as u8,
        ((argb >> 8) & 0xFF) as u8,
        (argb & 0xFF) as u8,
    )
}

fn make_avatar(index: usize) -> Rc<dyn IImage> {
    let size = AVATAR_SIZE as i32;
    let bitmap = WriteableBitmap::new(
        PixelSize::new(size, size),
        Vector::new(96.0, 96.0),
        Some(PixelFormat::RGBA8888),
        Some(AlphaFormat::Opaque),
    );
    let buffer = bitmap.lock();
    let rgba = avatar_rgba(index);
    let row = AVATAR_SIZE * 4;
    let row_bytes = buffer.row_bytes() as usize;
    buffer.with_data(&mut |pixels| {
        for y in 0..AVATAR_SIZE {
            pixels[y * row_bytes..y * row_bytes + row].copy_from_slice(&rgba[y * row..(y + 1) * row]);
        }
    });
    buffer.dispose();
    Rc::new(bitmap)
}

fn build_star_geometry(outer: f64, inner: f64, points: usize) -> Ref<Geometry> {
    let geo = StreamGeometry::new();
    let mut ctx = geo.open();
    let total = points * 2;
    for i in 0..total {
        let angle = (i as f64) * std::f64::consts::PI / (points as f64) - std::f64::consts::FRAC_PI_2;
        let r = if i % 2 == 0 { outer } else { inner };
        let pt = Point::new(angle.cos() * r, angle.sin() * r);
        if i == 0 {
            ctx.begin_figure(pt, true);
        } else {
            let prev_angle = ((i - 1) as f64) * std::f64::consts::PI / (points as f64) - std::f64::consts::FRAC_PI_2;
            let mid_angle = (prev_angle + angle) * 0.5;
            let ctrl_r = (outer + inner) * 0.58;
            let c1 = Point::new((mid_angle - 0.12).cos() * ctrl_r, (mid_angle - 0.12).sin() * ctrl_r);
            let c2 = Point::new((mid_angle + 0.12).cos() * ctrl_r, (mid_angle + 0.12).sin() * ctrl_r);
            ctx.cubic_bezier_to(c1, c2, pt, true);
        }
    }
    ctx.end_figure(true);
    ctx.dispose();
    geo.upcast()
}

fn build_connector_geometry(dx: f64, dy: f64) -> Ref<Geometry> {
    let geo = StreamGeometry::new();
    let mut ctx = geo.open();
    ctx.begin_figure(Point::new(0.0, 0.0), false);
    ctx.cubic_bezier_to(
        Point::new(dx * 0.45, 0.0),
        Point::new(dx * 0.55, dy),
        Point::new(dx, dy),
        true,
    );
    ctx.end_figure(false);
    ctx.dispose();
    geo.upcast()
}

fn build_wave_geometry(width: f64, height: f64, phase: f64) -> Ref<Geometry> {
    let geo = StreamGeometry::new();
    let mut ctx = geo.open();
    ctx.begin_figure(Point::new(0.0, height), true);
    let steps = 8;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = t * width;
        let y = height * 0.5 + (t * std::f64::consts::TAU + phase).sin() * height * 0.35;
        if i == 0 {
            ctx.line_to(Point::new(x, y), true);
        } else {
            let pt = (i - 1) as f64 / steps as f64;
            let px = pt * width;
            let py = height * 0.5 + (pt * std::f64::consts::TAU + phase).sin() * height * 0.35;
            ctx.cubic_bezier_to(
                Point::new(px + (x - px) * 0.35, py),
                Point::new(px + (x - px) * 0.65, y),
                Point::new(x, y),
                true,
            );
        }
    }
    ctx.line_to(Point::new(width, height), true);
    ctx.end_figure(true);
    ctx.dispose();
    geo.upcast()
}

/// Direct `DrawingContext` canvas benchmark control.
#[repr(C)]
pub struct CanvasBenchView {
    base: Control,
    scenario: CanvasScenario,
    tier: i32,
    freeze: i32,
    frame: Cell<i32>,
    first_frame_logged: Cell<bool>,
    bg_brush: Rc<dyn IBrush>,
    solid_brushes: Vec<Rc<dyn IBrush>>,
    alpha_brushes: Vec<Rc<dyn IBrush>>,
    thin_pens: Vec<Rc<dyn IPen>>,
    thick_pens: Vec<Rc<dyn IPen>>,
    alpha_pens: Vec<Rc<dyn IPen>>,
    grid_pen: Rc<dyn IPen>,
    card_bg: Rc<dyn IBrush>,
    card_border: Rc<dyn IPen>,
    badge_bg: Rc<dyn IBrush>,
    linear_brushes: Vec<Rc<dyn IBrush>>,
    radial_brushes: Vec<Rc<dyn IBrush>>,
    path_geometries: Vec<Ref<Geometry>>,
    connector_geometries: Vec<Ref<Geometry>>,
    avatars: Vec<Rc<dyn IImage>>,
    labels_small: Vec<FormattedText>,
    labels_medium: Vec<FormattedText>,
    labels_large: Vec<FormattedText>,
    card_shadow: BoxShadows,
}

ferro_class!(CanvasBenchView: Control);
ferro_impl_classes!(
    CanvasBenchView: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);

ferro_overrides! { impl VisualImpl for CanvasBenchView {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        let visual: &Visual = this;
        if let Some(top_level) = TopLevel::get_top_level(Some(visual)) {
            let view = this.to_ref();
            top_level.request_animation_frame(move |_| view.on_frame());
        }
    }

    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = this.bounds();
        let w = bounds.width.max(1280.0);
        let h = bounds.height.max(820.0);
        let frame = this.frame.get();
        let t = f64::from(frame) * 0.04;

        // Background fill
        context.fill_rectangle(&this.bg_brush, Rect::new(0.0, 0.0, w, h), 0.0);

        match this.scenario {
            CanvasScenario::Rects => this.render_rects(context, w, h, frame, t),
            CanvasScenario::Shapes => this.render_shapes(context, w, h, frame, t),
            CanvasScenario::Paths => this.render_paths(context, w, h, frame, t),
            CanvasScenario::Gradients => this.render_gradients(context, w, h, frame, t),
            CanvasScenario::Text => this.render_text(context, w, h, frame, t),
            CanvasScenario::Rich => this.render_rich(context, w, h, frame, t),
        }
    }
} }

impl CanvasBenchView {
    pub fn new(scenario: CanvasScenario, tier: i32, freeze: i32) -> Ref<Self> {
        let solid_brushes: Vec<Rc<dyn IBrush>> = PALETTE_ARGB.iter().map(|&c| brush(c)).collect();
        let alpha_brushes: Vec<Rc<dyn IBrush>> = PALETTE_ARGB
            .iter()
            .map(|&c| Rc::new(ImmutableSolidColorBrush::new(with_alpha(c, 0xB8))) as Rc<dyn IBrush>)
            .collect();
        let thin_pens: Vec<Rc<dyn IPen>> = PALETTE_ARGB
            .iter()
            .map(|&c| {
                Rc::new(ImmutablePen::new(
                    Some(Rc::new(ImmutableSolidColorBrush::new(argb_color(c)))),
                    1.5,
                    None,
                    PenLineCap::Round,
                    PenLineJoin::Round,
                    10.0,
                )) as Rc<dyn IPen>
            })
            .collect();
        let thick_pens: Vec<Rc<dyn IPen>> = PALETTE_ARGB
            .iter()
            .map(|&c| {
                Rc::new(ImmutablePen::new(
                    Some(Rc::new(ImmutableSolidColorBrush::new(argb_color(c)))),
                    5.5,
                    None,
                    PenLineCap::Round,
                    PenLineJoin::Round,
                    10.0,
                )) as Rc<dyn IPen>
            })
            .collect();
        let alpha_pens: Vec<Rc<dyn IPen>> = PALETTE_ARGB
            .iter()
            .map(|&c| {
                Rc::new(ImmutablePen::new(
                    Some(Rc::new(ImmutableSolidColorBrush::new(with_alpha(c, 0xA0)))),
                    2.5,
                    None,
                    PenLineCap::Round,
                    PenLineJoin::Round,
                    10.0,
                )) as Rc<dyn IPen>
            })
            .collect();
        let grid_pen: Rc<dyn IPen> = Rc::new(ImmutablePen::new(
            Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0x28, 0x94, 0xA3, 0xB8)))),
            1.0,
            None,
            PenLineCap::Flat,
            PenLineJoin::Miter,
            10.0,
        ));
        let card_border: Rc<dyn IPen> = Rc::new(ImmutablePen::new(
            Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0xFF, 0x33, 0x41, 0x55)))),
            1.0,
            None,
            PenLineCap::Flat,
            PenLineJoin::Miter,
            10.0,
        ));

        let mut linear_brushes: Vec<Rc<dyn IBrush>> = Vec::with_capacity(PALETTE_ARGB.len());
        let mut radial_brushes: Vec<Rc<dyn IBrush>> = Vec::with_capacity(PALETTE_ARGB.len());
        for i in 0..PALETTE_ARGB.len() {
            let c0 = argb_color(PALETTE_ARGB[i]);
            let c1 = argb_color(PALETTE_ARGB[(i + 3) % PALETTE_ARGB.len()]);
            let c2 = with_alpha(PALETTE_ARGB[(i + 5) % PALETTE_ARGB.len()], 0xD0);
            let stops = [
                ImmutableGradientStop::new(0.0, c0),
                ImmutableGradientStop::new(0.5, c1),
                ImmutableGradientStop::new(1.0, c2),
            ];
            linear_brushes.push(Rc::new(ImmutableLinearGradientBrush::from_stops(&stops)));
            radial_brushes.push(Rc::new(ImmutableRadialGradientBrush::new(
                &stops,
                1.0,
                None,
                None,
                GradientSpreadMethod::Pad,
                None,
                None,
                None,
                None,
                None,
            )));
        }

        let mut path_geometries = Vec::with_capacity(12);
        for i in 0..6 {
            path_geometries.push(build_star_geometry(28.0 + (i as f64) * 3.0, 12.0 + (i as f64) * 1.5, 5 + (i % 3)));
        }
        for i in 0..6 {
            path_geometries.push(build_wave_geometry(72.0, 42.0, i as f64 * 0.9));
        }
        let connector_geometries: Vec<Ref<Geometry>> = (0..8)
            .map(|i| build_connector_geometry(90.0 + (i as f64) * 14.0, ((i as i32) - 4) as f64 * 28.0))
            .collect();

        let avatars: Vec<Rc<dyn IImage>> = (0..AVATAR_COUNT).map(make_avatar).collect();

        let typeface = Typeface::new(FontFamily::new(DeviceRoboto::FAMILY));
        let white_fg = brush(0xFFF1F5F9);
        let muted_fg = brush(0xFF94A3B8);
        let accent_fg = brush(0xFF38BDF8);
        let labels_small: Vec<FormattedText> = (0..16)
            .map(|i| {
                FormattedText::new(
                    &format!("node-{i:02} · 60fps"),
                    locale!("en-US"),
                    FlowDirection::LeftToRight,
                    typeface.clone(),
                    11.0,
                    Some(muted_fg.clone()),
                )
            })
            .collect();
        let labels_medium: Vec<FormattedText> = (0..16)
            .map(|i| {
                FormattedText::new(
                    &format!("Artboard #{:03}", i + 1),
                    locale!("en-US"),
                    FlowDirection::LeftToRight,
                    typeface.clone(),
                    14.0,
                    Some(white_fg.clone()),
                )
            })
            .collect();
        let labels_large: Vec<FormattedText> = (0..8)
            .map(|i| {
                FormattedText::new(
                    &format!("Canvas Layer {}", i + 1),
                    locale!("en-US"),
                    FlowDirection::LeftToRight,
                    typeface.clone(),
                    18.0,
                    Some(accent_fg.clone()),
                )
            })
            .collect();

        let card_shadow = BoxShadows::new(BoxShadow {
            offset_x: 0.0,
            offset_y: 6.0,
            blur: 14.0,
            spread: 0.0,
            color: Color::from_argb(0x66, 0x00, 0x00, 0x00),
            is_inset: false,
        });

        instantiate(Self {
            base: Control::construct(),
            scenario,
            tier: tier.max(1),
            freeze,
            frame: Cell::new(0),
            first_frame_logged: Cell::new(false),
            bg_brush: brush(0xFF0F172A),
            solid_brushes,
            alpha_brushes,
            thin_pens,
            thick_pens,
            alpha_pens,
            grid_pen,
            card_bg: brush(0xFF1E293B),
            card_border,
            badge_bg: brush(0xFFEF4444),
            linear_brushes,
            radial_brushes,
            path_geometries,
            connector_geometries,
            avatars,
            labels_small,
            labels_medium,
            labels_large,
            card_shadow,
        })
    }

    fn on_frame(&self) {
        let visual: &Visual = self;
        let top_level = TopLevel::get_top_level(Some(visual));
        if crate::measurement::on_frame(top_level.as_deref()) {
            return;
        }
        if !self.first_frame_logged.get() {
            self.first_frame_logged.set(true);
            Launch::log("PERF first_frame");
        }
        let frame = Clock::advance();
        self.frame.set(frame);
        report_frame_rate();
        self.invalidate_visual();
        if self.freeze > 0 && frame >= self.freeze {
            Launch::log(&format!("PERF frozen frame={frame}"));
            return;
        }
        if let Some(top_level) = top_level {
            let view = self.to_ref();
            crate::measurement::request_next_scene(&top_level, move || view.on_frame());
        }
    }

    fn render_rects(&self, ctx: &mut DrawingContext, w: f64, h: f64, frame: i32, t: f64) {
        let count = (250 * self.tier).clamp(250, 6000) as usize;
        let cols = 50usize;
        let cell_w = (w - 32.0) / cols as f64;
        let rows = (count + cols - 1) / cols;
        let cell_h = (h - 32.0) / rows.max(1) as f64;
        let n_colors = self.solid_brushes.len();
        let no_shadow = BoxShadows::default();

        for i in 0..count {
            let col = i % cols;
            let row = i / cols;
            let wave = (t + (col as f64) * 0.15 + (row as f64) * 0.1).sin();
            let x = 16.0 + col as f64 * cell_w + wave * 3.0;
            let y = 16.0 + row as f64 * cell_h + (t * 0.7 + (i as f64) * 0.05).cos() * 2.0;
            let rw = (cell_w - 3.0).max(6.0);
            let rh = (cell_h - 3.0).max(6.0);
            let ci = (i + (frame as usize / 8)) % n_colors;
            let fill = if i % 3 == 0 { &self.alpha_brushes[ci] } else { &self.solid_brushes[ci] };
            let pen = if i % 4 == 0 { Some(&self.thin_pens[(ci + 2) % n_colors]) } else { None };
            let rect = Rect::new(x, y, rw, rh);
            if i % 5 == 0 {
                // Non-uniform corner radii
                let rr = RoundedRect::from_corner_radius(rect, CornerRadius::new(6.0, 2.0, 6.0, 2.0));
                ctx.draw_rounded_rectangle(Some(fill), pen, rr, &no_shadow);
            } else {
                let r = if i % 2 == 0 { 4.0 } else { 0.0 };
                ctx.draw_rectangle(Some(fill), pen, rect, r, r, &no_shadow);
            }
        }
    }

    fn render_shapes(&self, ctx: &mut DrawingContext, w: f64, h: f64, frame: i32, t: f64) {
        let count = (200 * self.tier).clamp(200, 4000) as usize;
        let n_colors = self.solid_brushes.len();
        let zoom = 1.0 + 0.15 * (t * 0.6).sin();
        let pan_x = 24.0 * (t * 0.5).cos();
        let pan_y = 18.0 * (t * 0.4).sin();
        let cam = ctx.push_transform(
            Matrix::create_translation(-w * 0.5, -h * 0.5)
                * Matrix::create_scale(zoom, zoom)
                * Matrix::create_translation(w * 0.5 + pan_x, h * 0.5 + pan_y),
        );

        let cols = 40usize;
        let cell_w = (w - 40.0) / cols as f64;
        let rows = (count / 2 + cols - 1) / cols;
        let cell_h = (h - 40.0) / rows.max(1) as f64;

        // Half ellipses (solid, alpha, stroked), half lines (thin, thick, alpha)
        for i in 0..(count / 2) {
            let col = i % cols;
            let row = i / cols;
            let cx = 20.0 + (col as f64 + 0.5) * cell_w + (t + i as f64 * 0.1).sin() * 3.0;
            let cy = 20.0 + (row as f64 + 0.5) * cell_h + (t + i as f64 * 0.07).cos() * 3.0;
            let rx = (cell_w * 0.42).max(4.0);
            let ry = (cell_h * 0.42).max(4.0);
            let ci = (i + frame as usize / 6) % n_colors;
            let fill = if i % 2 == 0 { &self.solid_brushes[ci] } else { &self.alpha_brushes[ci] };
            let pen = if i % 3 == 0 { Some(&self.thin_pens[(ci + 1) % n_colors]) } else { None };
            ctx.draw_ellipse_at(Some(fill), pen, Point::new(cx, cy), rx, ry);
        }
        for i in 0..(count / 2) {
            let col = i % cols;
            let row = i / cols;
            let x0 = 20.0 + col as f64 * cell_w;
            let y0 = 20.0 + row as f64 * cell_h;
            let angle = t + (i as f64) * 0.13;
            let len = cell_w.min(cell_h) * 0.9;
            let x1 = x0 + angle.cos() * len;
            let y1 = y0 + angle.sin() * len;
            let ci = i % n_colors;
            let pen = match i % 3 {
                0 => &self.thin_pens[ci],
                1 => &self.thick_pens[ci],
                _ => &self.alpha_pens[ci],
            };
            ctx.draw_line(pen, Point::new(x0, y0), Point::new(x1, y1));
        }
        ctx.pop(cam);
    }

    fn render_paths(&self, ctx: &mut DrawingContext, w: f64, h: f64, _frame: i32, t: f64) {
        let count = (50 * self.tier).clamp(50, 1200) as usize;
        let cols = 20usize;
        let rows = (count + cols - 1) / cols;
        let cell_w = (w - 40.0) / cols as f64;
        let cell_h = (h - 40.0) / rows.max(1) as f64;
        let n_colors = self.solid_brushes.len();
        let n_geos = self.path_geometries.len();

        for i in 0..count {
            let col = i % cols;
            let row = i / cols;
            let cx = 20.0 + (col as f64 + 0.5) * cell_w;
            let cy = 20.0 + (row as f64 + 0.5) * cell_h;
            let angle = t * 0.7 + (i as f64) * 0.11;
            let scale = 0.55 + 0.15 * (t + i as f64 * 0.2).sin();
            let xf = ctx.push_transform(
                Matrix::create_scale(scale, scale)
                    * Matrix::create_rotation(angle)
                    * Matrix::create_translation(cx, cy),
            );
            let ci = i % n_colors;
            let geo = &self.path_geometries[i % n_geos];
            let fill = if i % 3 == 0 { &self.alpha_brushes[ci] } else { &self.solid_brushes[ci] };
            let pen = if i % 2 == 0 { Some(&self.thin_pens[(ci + 2) % n_colors]) } else { None };
            ctx.draw_geometry(Some(fill), pen, geo);
            ctx.pop(xf);
        }
    }

    fn render_gradients(&self, ctx: &mut DrawingContext, w: f64, h: f64, frame: i32, t: f64) {
        let count = (150 * self.tier).clamp(150, 3000) as usize;
        let cols = 30usize;
        let rows = (count + cols - 1) / cols;
        let cell_w = (w - 32.0) / cols as f64;
        let cell_h = (h - 32.0) / rows.max(1) as f64;
        let n_grad = self.linear_brushes.len();
        let no_shadow = BoxShadows::default();

        for i in 0..count {
            let col = i % cols;
            let row = i / cols;
            let x = 16.0 + col as f64 * cell_w + (t + col as f64 * 0.2).sin() * 2.5;
            let y = 16.0 + row as f64 * cell_h + (t + row as f64 * 0.15).cos() * 2.5;
            let rw = (cell_w - 4.0).max(8.0);
            let rh = (cell_h - 4.0).max(8.0);
            let gi = (i + frame as usize / 10) % n_grad;
            let brush = if i % 2 == 0 { &self.linear_brushes[gi] } else { &self.radial_brushes[gi] };
            if i % 3 == 0 {
                ctx.draw_ellipse_at(Some(brush), None, Point::new(x + rw * 0.5, y + rh * 0.5), rw * 0.5, rh * 0.5);
            } else {
                ctx.draw_rectangle(Some(brush), None, Rect::new(x, y, rw, rh), 5.0, 5.0, &no_shadow);
            }
        }
    }

    fn render_text(&self, ctx: &mut DrawingContext, w: f64, h: f64, _frame: i32, t: f64) {
        let count = (120 * self.tier).clamp(120, 2400) as usize;
        let cols = 12usize;
        let rows = (count + cols - 1) / cols;
        let cell_w = (w - 24.0) / cols as f64;
        let cell_h = (h - 24.0) / rows.max(1) as f64;
        let zoom = 1.0 + 0.12 * (t * 0.5).sin();
        let cam = ctx.push_transform(
            Matrix::create_translation(-w * 0.5, -h * 0.5)
                * Matrix::create_scale(zoom, zoom)
                * Matrix::create_translation(w * 0.5, h * 0.5),
        );

        for i in 0..count {
            let col = i % cols;
            let row = i / cols;
            let x = 12.0 + col as f64 * cell_w + (t + row as f64 * 0.2).sin() * 2.0;
            let y = 12.0 + row as f64 * cell_h;
            if i % 6 == 0 {
                let rot = ctx.push_transform(
                    Matrix::create_translation(-x, -y)
                        * Matrix::create_rotation(0.08 * (t + i as f64 * 0.1).sin())
                        * Matrix::create_translation(x, y),
                );
                ctx.draw_text(&self.labels_medium[i % self.labels_medium.len()], Point::new(x, y));
                ctx.pop(rot);
            } else if i % 9 == 0 {
                ctx.draw_text(&self.labels_large[i % self.labels_large.len()], Point::new(x, y));
            } else {
                ctx.draw_text(&self.labels_small[i % self.labels_small.len()], Point::new(x, y));
            }
        }
        ctx.pop(cam);
    }

    fn render_rich(&self, ctx: &mut DrawingContext, w: f64, h: f64, _frame: i32, t: f64) {
        let cards = (12 * self.tier).clamp(24, 240) as usize;
        let zoom = 1.0 + 0.18 * (t * 0.45).sin();
        let pan_x = 40.0 * (t * 0.35).cos();
        let pan_y = 26.0 * (t * 0.28).sin();
        let cam = ctx.push_transform(
            Matrix::create_translation(-w * 0.5, -h * 0.5)
                * Matrix::create_scale(zoom, zoom)
                * Matrix::create_translation(w * 0.5 + pan_x, h * 0.5 + pan_y),
        );

        // 1. Infinite canvas grid lines
        let step = 40.0;
        let mut gx = 0.0;
        while gx <= w {
            ctx.draw_line(&self.grid_pen, Point::new(gx, 0.0), Point::new(gx, h));
            gx += step;
        }
        let mut gy = 0.0;
        while gy <= h {
            ctx.draw_line(&self.grid_pen, Point::new(0.0, gy), Point::new(w, gy));
            gy += step;
        }

        // 2. Bezier connectors between artboards/nodes
        let cols = 12usize;
        let rows = (cards + cols - 1) / cols;
        let card_w = (w - 60.0) / cols as f64 - 10.0;
        let card_h = (h - 60.0) / rows.max(1) as f64 - 10.0;
        let n_colors = self.solid_brushes.len();
        let n_conn = self.connector_geometries.len();

        for i in 0..cards {
            let col = i % cols;
            let row = i / cols;
            let x = 30.0 + col as f64 * (card_w + 10.0) + card_w;
            let y = 30.0 + row as f64 * (card_h + 10.0) + card_h * 0.5;
            let xf = ctx.push_transform(Matrix::create_translation(x, y));
            ctx.draw_geometry(None, Some(&self.alpha_pens[i % n_colors]), &self.connector_geometries[i % n_conn]);
            ctx.pop(xf);
        }

        // 3. Shadowed rounded artboards with gradient header, rounded-clipped avatar, opacity badge, and labels
        let no_shadow = BoxShadows::default();
        for i in 0..cards {
            let col = i % cols;
            let row = i / cols;
            let x = 30.0 + col as f64 * (card_w + 10.0);
            let y = 30.0 + row as f64 * (card_h + 10.0);
            let card_rect = Rect::new(x, y, card_w.max(60.0), card_h.max(48.0));

            // Card with BoxShadow + border
            ctx.draw_rectangle(Some(&self.card_bg), Some(&self.card_border), card_rect, 8.0, 8.0, &self.card_shadow);

            // Clipped card interior
            let clip = ctx.push_clip(card_rect);

            // Gradient top accent bar
            let bar_rect = Rect::new(x + 1.0, y + 1.0, (card_rect.width - 2.0).max(4.0), 6.0);
            ctx.draw_rectangle(
                Some(&self.linear_brushes[i % self.linear_brushes.len()]),
                None,
                bar_rect,
                3.0,
                3.0,
                &no_shadow,
            );

            // Rounded-clipped bitmap thumbnail (shared across 8 avatars)
            let av_rect = Rect::new(x + 6.0, y + 12.0, 24.0, 24.0);
            {
                let av_clip = ctx.push_rounded_clip(RoundedRect::from_corner_radius(av_rect, CornerRadius::uniform(12.0)));
                let av = &self.avatars[i % self.avatars.len()];
                ctx.draw_image_with_rects(
                    av.as_ref(),
                    Rect::new(0.0, 0.0, AVATAR_SIZE as f64, AVATAR_SIZE as f64),
                    av_rect,
                );
                ctx.pop(av_clip);
            }

            // Title + subtitle text
            ctx.draw_text(&self.labels_medium[i % self.labels_medium.len()], Point::new(x + 34.0, y + 11.0));
            ctx.draw_text(&self.labels_small[i % self.labels_small.len()], Point::new(x + 34.0, y + 27.0));

            // Semi-transparent status badge via push_opacity
            if i % 3 == 0 {
                let badge = Rect::new(x + card_rect.width - 26.0, y + 10.0, 20.0, 12.0);
                let op = ctx.push_opacity(0.85);
                ctx.draw_rectangle(Some(&self.badge_bg), None, badge, 6.0, 6.0, &no_shadow);
                ctx.pop(op);
            }

            ctx.pop(clip);
        }
        ctx.pop(cam);
    }
}
