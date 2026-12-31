use crate::{
    bitmap::Bitmap,
    ffi,
    fonts::{NativeFont, Typeface},
    geometry::{self, Geometry, NativePath},
};
use ferroui_rendering_contracts::{
    media::{imaging::BitmapBlendingMode, *},
    platform::*,
    Matrix, PixelSize, Point, Rect, RoundedRect, Vector,
};
use kurbo::{BezPath, Shape};
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    sync::{Arc, OnceLock},
};
#[path = "effects.rs"]
mod effects;
#[path = "tiles.rs"]
mod tiles;

pub(crate) fn unsupported(feature: &'static str) {
    static WARNED: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut warned = WARNED.lock().unwrap();
    if !warned.contains(&feature) {
        eprintln!("ferroui-direct2d: unsupported {feature}");
        warned.push(feature)
    }
}
pub(crate) struct PositionedRun(ffi::Owned);
// SAFETY: native glyph data is immutable. Its bounded ink-bounds cache and all
// native access/release are serialized by the Windows bridge.
unsafe impl Sync for PositionedRun {}
pub(crate) enum DrawResource {
    Glyphs(Arc<PositionedRun>),
    Path(Arc<NativePath>),
}
#[derive(Default)]
pub(crate) struct DrawBatch {
    pub commands: Vec<ffi::DrawCommand>,
    pub glyphs: Vec<Arc<PositionedRun>>,
    pub paths: Vec<Arc<NativePath>>,
}
// SAFETY: each queued pointer refers to an immutable resource retained until
// the batch is flushed. Bitmap access and queuing are serialized by its mutexes.
unsafe impl Send for DrawBatch {}
pub struct GlyphRun {
    pub font: Arc<NativeFont>,
    simulations: FontSimulations,
    pub size: f64,
    pub origin: Point,
    pub ids: Vec<u16>,
    pub positions: Vec<f64>,
    advances: Vec<f64>,
    outlines: OnceLock<BezPath>,
    positioned: OnceLock<Arc<PositionedRun>>,
    pub bounds: Rect,
}
impl GlyphRun {
    pub fn new(
        face: &GlyphTypeface,
        size: f64,
        glyphs: &[text_formatting::GlyphInfo],
        origin: Point,
    ) -> Self {
        let typeface = face.platform_typeface().as_any().downcast_ref::<Typeface>().expect("Direct2D typeface");
        // The simulations to apply: not those DirectWrite applies inside the face.
        let simulations = typeface.applied_simulations();
        let font = typeface.font.clone();
        let mut ids = Vec::with_capacity(glyphs.len());
        let mut positions = Vec::with_capacity(glyphs.len().saturating_mul(2));
        let mut advances = Vec::with_capacity(glyphs.len());
        let mut x = origin.x;
        for g in glyphs {
            ids.push(g.glyph_index);
            advances.push(g.glyph_advance);
            positions.extend([x + g.glyph_offset.x, origin.y + g.glyph_offset.y]);
            x += g.glyph_advance;
        }
        let mut b = [0.; 4];
        if simulations.is_empty() {
            unsafe {
                ffi::d2_glyph_run_bounds(
                    font.raw(),
                    size,
                    ids.as_ptr(),
                    positions.as_ptr(),
                    ids.len(),
                    b.as_mut_ptr(),
                );
            }
        }
        let bounds = Rect::new(b[0], b[1], b[2], b[3]);
        let mut result = Self {
            font,
            simulations,
            size,
            origin,
            ids,
            positions,
            advances,
            outlines: OnceLock::new(),
            positioned: OnceLock::new(),
            bounds,
        };
        if !simulations.is_empty() {
            // Synthetic bold/oblique change ink bounds and use outline drawing.
            let b = result.outlines().bounding_box();
            result.bounds = Rect::new(b.x0, b.y0, b.width(), b.height());
        }
        result
    }
    pub(crate) fn outlines(&self) -> &BezPath {
        self.outlines.get_or_init(|| {
            let mut outlines = BezPath::new();
            for (&id, p) in self.ids.iter().zip(self.positions.chunks_exact(2)) {
                let raw = unsafe { ffi::d2_glyph_path(self.font.raw(), id, self.size) };
                if raw.is_null() {
                    continue;
                }
                let path = unsafe { ffi::Owned::new(raw) };
                let mut outline = geometry::from_native(path.0);
                if self.simulations.contains(FontSimulations::Oblique) {
                    outline = kurbo::Affine::new([1., 0., -0.2, 1., 0., 0.]) * outline;
                }
                if self.simulations.contains(FontSimulations::Bold) {
                    let raw = geometry::native(&outline);
                    unsafe {
                        let stroke = ffi::Owned::new(ffi::d2_stroke(
                            raw.0,
                            self.size / 24.,
                            1,
                            1,
                            10.,
                            std::ptr::null(),
                            0,
                            0.,
                        ));
                        let union = ffi::d2_combine(raw.0, stroke.0, 0, 0, 0);
                        if !union.is_null() {
                            outline = geometry::from_native(ffi::Owned::new(union).0);
                        }
                    }
                }
                outlines.extend(
                    (kurbo::Affine::translate((p[0], p[1])) * outline)
                        .elements()
                        .iter()
                        .copied(),
                );
            }
            outlines
        })
    }
    fn positioned(&self) -> Arc<PositionedRun> {
        self.positioned
            .get_or_init(|| unsafe {
                Arc::new(PositionedRun(ffi::Owned::new(
                    ffi::d2_positioned_glyph_run(
                        self.font.raw(),
                        self.size,
                        self.ids.as_ptr(),
                        self.positions.as_ptr(),
                        self.ids.len(),
                        self.advances.as_ptr(),
                    ),
                )))
            })
            .clone()
    }
}
impl IGlyphRunImpl for GlyphRun {
    fn font_rendering_em_size(&self) -> f64 {
        self.size
    }
    fn baseline_origin(&self) -> Point {
        self.origin
    }
    fn bounds(&self) -> Rect {
        self.bounds
    }
    fn get_intersections(&self, lower: f32, upper: f32) -> Vec<f32> {
        if !lower.is_finite() || !upper.is_finite() || upper <= lower {
            return vec![];
        }
        let outlines = self.outlines();
        if outlines.is_empty() {
            return vec![];
        }
        let path = geometry::native(
            &(kurbo::Affine::translate((-self.origin.x, -self.origin.y)) * outlines.clone()),
        );
        let bytes = unsafe {
            ffi::Owned::new(ffi::d2_path_intercepts(path.0, lower as f64, upper as f64)).bytes()
        };
        let mut intervals: Vec<_> = bytes
            .chunks_exact(8)
            .map(|p| {
                (
                    f32::from_ne_bytes(p[..4].try_into().unwrap()),
                    f32::from_ne_bytes(p[4..].try_into().unwrap()),
                )
            })
            .collect();
        intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = vec![];
        for (a, b) in intervals {
            if let Some(last) = merged.last_mut() {
                if a <= last.1 {
                    last.1 = last.1.max(b);
                    continue;
                }
            }
            merged.push((a, b));
        }
        merged.into_iter().flat_map(|(a, b)| [a, b]).collect()
    }
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
}
fn color(c: Color, opacity: f64) -> [f64; 4] {
    [
        c.r as f64 / 255.,
        c.g as f64 / 255.,
        c.b as f64 / 255.,
        c.a as f64 / 255. * opacity,
    ]
}
fn rounded(r: RoundedRect) -> BezPath {
    let b = r.rect;
    let mut p = BezPath::new();
    if b.width <= 0. || b.height <= 0. {
        return p;
    }
    let mut radii = [
        r.radii_top_left,
        r.radii_top_right,
        r.radii_bottom_right,
        r.radii_bottom_left,
    ]
    .map(|v| {
        if !v.x.is_finite() || !v.y.is_finite() || v.x <= 0. || v.y <= 0. {
            Vector::ZERO
        } else {
            v
        }
    });
    // Neighboring radii share the available side. Scale all corners together
    // only when their sums overlap, preserving asymmetric elliptical corners.
    let [tl, tr, br, bl] = radii;
    let mut scale = 1.0_f64;
    for (length, sum) in [
        (b.width, tl.x + tr.x),
        (b.width, bl.x + br.x),
        (b.height, tl.y + bl.y),
        (b.height, tr.y + br.y),
    ] {
        if sum > length {
            scale = scale.min(length / sum);
        }
    }
    for radius in &mut radii {
        *radius *= scale;
    }
    let [tl, tr, br, bl] = radii;
    let k = 0.5522847498307936;
    // A square corner is one point: no curve without a radius and no side without a length,
    // so that the figure has no segment of zero length.
    let start = (b.x + tl.x, b.y);
    let mut last = start;
    p.move_to(start);
    let side = |p: &mut BezPath, to: (f64, f64), last: &mut (f64, f64)| {
        if *last != to {
            p.line_to(to);
            *last = to;
        }
    };
    side(&mut p, (b.right() - tr.x, b.y), &mut last);
    if tr.x > 0. {
        last = (b.right(), b.y + tr.y);
        p.curve_to((b.right() - tr.x + k * tr.x, b.y), (b.right(), b.y + tr.y - k * tr.y), last);
    }
    side(&mut p, (b.right(), b.bottom() - br.y), &mut last);
    if br.x > 0. {
        last = (b.right() - br.x, b.bottom());
        p.curve_to((b.right(), b.bottom() - br.y + k * br.y), (b.right() - br.x + k * br.x, b.bottom()), last);
    }
    side(&mut p, (b.x + bl.x, b.bottom()), &mut last);
    if bl.x > 0. {
        last = (b.x, b.bottom() - bl.y);
        p.curve_to((b.x + bl.x - k * bl.x, b.bottom()), (b.x, b.bottom() - bl.y + k * bl.y), last);
    }
    if tl.x > 0. {
        side(&mut p, (b.x, b.y + tl.y), &mut last);
        p.curve_to((b.x, b.y + tl.y - k * tl.y), (b.x + tl.x - k * tl.x, b.y), start);
    }
    p.close_path();
    p
}

struct CachedRoundedPath {
    key: [u64; 12],
    path: Arc<NativePath>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static ROUNDED_PATHS: RefCell<Box<[Option<CachedRoundedPath>]>> =
        RefCell::new(std::iter::repeat_with(|| None).take(2048).collect());
}

pub(crate) fn trim_path_cache() {
    ROUNDED_PATHS.with_borrow_mut(|paths| {
        for slot in paths.iter_mut() {
            *slot = None;
        }
    });
}

fn rounded_native(r: RoundedRect) -> Arc<NativePath> {
    let key = [
        r.rect.x, r.rect.y, r.rect.width, r.rect.height,
        r.radii_top_left.x, r.radii_top_left.y,
        r.radii_top_right.x, r.radii_top_right.y,
        r.radii_bottom_right.x, r.radii_bottom_right.y,
        r.radii_bottom_left.x, r.radii_bottom_left.y,
    ].map(f64::to_bits);
    let mut hash = DefaultHasher::new();
    key.hash(&mut hash);
    ROUNDED_PATHS.with_borrow_mut(|paths| {
        let index = hash.finish() as usize % paths.len();
        let slot = &mut paths[index];
        if let Some(cached) = slot.as_ref().filter(|cached| cached.key == key) {
            return cached.path.clone();
        }
        let path = Arc::new(NativePath(geometry::native(&rounded(r))));
        *slot = Some(CachedRoundedPath { key, path: path.clone() });
        path
    })
}

fn solid_color(brush: &dyn IBrush) -> Option<Color> {
    // Immediate drawing can hand the backend a XAML brush without its
    // composition graph. Use the brush's fallback color in that case.
    brush.as_solid_color_brush()
        .map(|solid| solid.color())
        .or_else(|| brush.fallback_color())
}
fn blend(b: BitmapBlendingMode) -> Option<i32> {
    Some(match b {
        BitmapBlendingMode::Unspecified | BitmapBlendingMode::SourceOver => 0,
        BitmapBlendingMode::Multiply => 1,
        BitmapBlendingMode::Screen => 2,
        BitmapBlendingMode::Overlay => 3,
        BitmapBlendingMode::Darken => 4,
        BitmapBlendingMode::Lighten => 5,
        BitmapBlendingMode::ColorDodge => 6,
        BitmapBlendingMode::ColorBurn => 7,
        BitmapBlendingMode::SoftLight => 8,
        BitmapBlendingMode::HardLight => 9,
        BitmapBlendingMode::Difference => 10,
        BitmapBlendingMode::Exclusion => 11,
        BitmapBlendingMode::Hue => 12,
        BitmapBlendingMode::Saturation => 13,
        BitmapBlendingMode::Color => 14,
        BitmapBlendingMode::Luminosity => 15,
        BitmapBlendingMode::Source => 17,
        BitmapBlendingMode::SourceIn => 18,
        BitmapBlendingMode::SourceOut => 19,
        BitmapBlendingMode::SourceAtop => 20,
        BitmapBlendingMode::DestinationOver => 21,
        BitmapBlendingMode::DestinationIn => 22,
        BitmapBlendingMode::DestinationOut => 23,
        BitmapBlendingMode::DestinationAtop => 24,
        BitmapBlendingMode::Xor => 25,
        BitmapBlendingMode::Plus => 27,
        BitmapBlendingMode::Destination => return None,
    })
}
pub struct DrawingContext {
    bitmap: Bitmap,
    transform: Matrix,
    scale: Vector,
    finished: Option<Box<dyn FnOnce()>>,
    disposed: bool,
    masks: Vec<(Option<SharedBrush>, Rect, Matrix)>,
    options: Vec<RenderOptions>,
    text_options: Vec<TextOptions>,
    effects: Vec<effects::State>,
    pixels: Vec<effects::PixelState>,
}
impl DrawingContext {
    /// Whether the baseline of a run with the text options `text` is moved onto a row of device
    /// pixels: while the text is upright, unless the options turn it off, and with unspecified
    /// options not under a scale below one, as in the other backends (#2217).
    fn snaps_baseline(&self, text: TextOptions) -> bool {
        let (t, x, y) = (&self.transform, self.scale.x, self.scale.y);
        t.m12 == 0.
            && t.m21 == 0.
            && text
                .for_device_transform((t.m11 * x) as f32, (t.m12 * y) as f32, (t.m21 * x) as f32, (t.m22 * y) as f32)
                .baseline_pixel_alignment
                != BaselinePixelAlignment::Unaligned
    }

    pub fn new(bitmap: Bitmap, scaled: bool, finished: Option<Box<dyn FnOnce()>>) -> Self {
        let dpi = IBitmapImpl::dpi(&bitmap);
        bitmap.context(|c| unsafe { ffi::d2_save(c) });
        Self {
            bitmap,
            transform: Matrix::IDENTITY,
            scale: if scaled {
                Vector::new(dpi.x / 96., dpi.y / 96.)
            } else {
                Vector::new(1., 1.)
            },
            finished,
            disposed: false,
            masks: Vec::new(),
            options: Vec::new(),
            text_options: Vec::new(),
            effects: Vec::new(),
            pixels: Vec::new(),
        }
    }
    fn prepare(&self) -> bool {
        let m = self.transform;
        // Never install a singular CTM: resetting it with its inverse would
        // poison subsequent draws in the same native context.
        if (m.m11 * m.m22 - m.m12 * m.m21).abs() < 1e-15 {
            return false;
        }
        self.bitmap.context(|c| unsafe {
            ffi::d2_set_transform(
                c,
                m.m11,
                m.m12,
                m.m21,
                m.m22,
                m.m31,
                m.m32,
                self.scale.x,
                self.scale.y,
            );
            // The bitmap blending mode belongs to bitmap draws only. Every other
            // primitive is blended source-over; draw_bitmap applies the mode itself.
            let options = self.options.last().copied().unwrap_or_default();
            ffi::d2_gpu_render_options(
                c,
                0,
                (options.edge_mode == EdgeMode::Aliased) as i32,
                options.bitmap_interpolation_mode as i32,
            );
        });
        true
    }
    fn command(&self, kind: i32) -> Option<ffi::DrawCommand> {
        let m = self.transform;
        if (m.m11 * m.m22 - m.m12 * m.m21).abs() < 1e-15 {
            return None;
        }
        let options = self.options.last().copied().unwrap_or_default();
        Some(ffi::DrawCommand {
            kind,
            matrix: [
                m.m11 * self.scale.x,
                m.m12 * self.scale.y,
                m.m21 * self.scale.x,
                m.m22 * self.scale.y,
                m.m31 * self.scale.x,
                m.m32 * self.scale.y,
            ],
            blend: 0,
            aliased: (options.edge_mode == EdgeMode::Aliased) as i32,
            interpolation: options.bitmap_interpolation_mode as i32,
            ..Default::default()
        })
    }
    fn queue_solid(
        &self,
        geometry: impl FnOnce() -> Arc<NativePath>,
        paint: Color,
        opacity: f64,
        rule: FillRule,
    ) {
        if let Some(mut command) = self.command(3) {
            let geometry = geometry();
            command.resource = geometry.0 .0;
            command.params = color(paint, opacity);
            command.fill_even_odd = i32::from(rule == FillRule::EvenOdd);
            self.bitmap.queue(command, Some(DrawResource::Path(geometry)));
        }
    }
    fn queue_solid_glyph_run(&self, paint: Color, opacity: f64, run: &GlyphRun) {
        let [r, g, b, a] = color(paint, opacity);
        let Some(mut command) = self.command(2) else {
            return;
        };
        let (shift, aliased) = {
            let text = self.text_options.last().copied().unwrap_or_default();
            let options = self.options.last().copied().unwrap_or_default();
            let mode = if text.text_rendering_mode == TextRenderingMode::Unspecified {
                options.text_rendering_mode
            } else {
                text.text_rendering_mode
            };
            let shift = if self.snaps_baseline(text) {
                let baseline =
                    (run.origin.y * self.transform.m22 + self.transform.m32) * self.scale.y;
                (baseline.round() - baseline) / (self.transform.m22 * self.scale.y)
            } else {
                0.
            };
            (shift, (mode == TextRenderingMode::Alias) as i32)
        };
        let positioned = run.positioned();
        command.resource = positioned.0 .0;
        command.params = [r, g, b, a];
        command.shift = shift;
        command.text_aliased = aliased;
        self.bitmap.queue(command, Some(DrawResource::Glyphs(positioned)));
    }
    fn fill(&mut self, path: &BezPath, rule: FillRule, brush: &dyn IBrush, bounds: impl FnOnce() -> Rect) {
        if let Some(paint) = solid_color(brush) {
            self.queue_solid(
                || Arc::new(NativePath(geometry::native(path))),
                paint,
                brush.opacity(),
                rule,
            );
            return;
        }
        if !self.prepare() {
            return;
        }
        let native = geometry::native(path);
        let opacity = brush.opacity();
        let bounds = bounds();
        self.bitmap.context(|c| unsafe {
            ffi::d2_save(c);
            ffi::d2_clip(c, native.0, i32::from(rule == FillRule::EvenOdd))
        });
        if let Some(gradient) = brush.as_gradient_brush() {
            // The geometry clip stays in the visual's coordinates. Brush transforms
            // affect only paint coordinates, including WinUI's reflected underline.
            let mut paint = Matrix::IDENTITY;
            if let Some(relative) = brush
                .relative_transform()
                .filter(|_| bounds.width > 0. && bounds.height > 0.)
            {
                paint = Matrix::create_translation(-bounds.x, -bounds.y)
                    * Matrix::create_scale(1. / bounds.width, 1. / bounds.height)
                    * relative.value()
                    * Matrix::create_scale(bounds.width, bounds.height)
                    * Matrix::create_translation(bounds.x, bounds.y);
            }
            if let Some(absolute) = brush.transform() {
                let origin = brush.transform_origin().to_pixels_rect(bounds);
                paint *= Matrix::create_translation(-origin.x, -origin.y)
                    * absolute.value()
                    * Matrix::create_translation(origin.x, origin.y);
            }
            let paint = paint * self.transform;
            if paint.try_invert().is_none() {
                self.bitmap.context(|c| unsafe { ffi::d2_restore(c) });
                return;
            }
            self.bitmap.context(|c| unsafe {
                ffi::d2_set_transform(
                    c,
                    paint.m11,
                    paint.m12,
                    paint.m21,
                    paint.m22,
                    paint.m31,
                    paint.m32,
                    self.scale.x,
                    self.scale.y,
                )
            });
            self.bitmap.context(|c| unsafe {
                ffi::d2_gpu_gradient_options(c, gradient.spread_method() as i32, 1., 0.)
            });
            let stops = gradient.gradient_stops();
            let mut entries: Vec<_> = stops
                .iter()
                .map(|s| (s.offset().clamp(0., 1.), color(s.color(), opacity)))
                .collect();
            entries.sort_by(|a, b| a.0.total_cmp(&b.0));
            if !entries.is_empty() {
                let locations: Vec<_> = entries.iter().map(|e| e.0).collect();
                let colors: Vec<_> = entries.iter().flat_map(|e| e.1).collect();
                if let Some(g) = brush.as_linear_gradient_brush() {
                    let a = g.start_point().to_pixels_rect(bounds);
                    let b = g.end_point().to_pixels_rect(bounds);
                    self.bitmap.context(|c| unsafe {
                        ffi::d2_gradient(
                            c,
                            colors.as_ptr(),
                            locations.as_ptr(),
                            locations.len(),
                            a.x,
                            a.y,
                            b.x,
                            b.y,
                            0.,
                            0,
                        )
                    });
                } else if let Some(g) = brush.as_radial_gradient_brush() {
                    let a = g.gradient_origin().to_pixels_rect(bounds);
                    let b = g.center().to_pixels_rect(bounds);
                    let radius = g.radius_x().to_value(bounds.width).abs();
                    self.bitmap.context(|c| unsafe {
                        ffi::d2_gpu_gradient_options(
                            c,
                            gradient.spread_method() as i32,
                            radius / g.radius_y().to_value(bounds.height).abs().max(1e-12),
                            0.,
                        )
                    });
                    self.bitmap.context(|c| unsafe {
                        ffi::d2_gradient(
                            c,
                            colors.as_ptr(),
                            locations.as_ptr(),
                            locations.len(),
                            a.x,
                            a.y,
                            b.x,
                            b.y,
                            radius,
                            1,
                        )
                    });
                } else if let Some(g) = brush.as_conic_gradient_brush() {
                    let center = g.center().to_pixels_rect(bounds);
                    self.bitmap.context(|c| unsafe {
                        ffi::d2_gpu_gradient_options(
                            c,
                            gradient.spread_method() as i32,
                            1.,
                            g.angle(),
                        );
                        ffi::d2_gradient(
                            c,
                            colors.as_ptr(),
                            locations.as_ptr(),
                            locations.len(),
                            center.x,
                            center.y,
                            center.x,
                            center.y,
                            0.,
                            2,
                        );
                    });
                }
            }
        } else if let Some(image) = brush.as_image_brush() {
            if let Some(bitmap) = image.source().and_then(|s| s.get_bitmap()) {
                self.tile_brush(image, &*bitmap, bounds);
            }
        } else if let Some(scene) = brush.as_scene_brush() {
            self.scene_brush(scene, bounds);
        } else {
            unsupported(std::any::type_name_of_val(brush))
        }
        self.bitmap.context(|c| unsafe { ffi::d2_restore(c) });
    }
    fn shape(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        stroke: &BezPath,
        fill: Option<&BezPath>,
        rule: FillRule,
    ) {
        // Relative brush coordinates resolve against the bounds of the geometry
        // for the fill, and against those bounds grown by half the pen thickness
        // for the outline.
        let bounds = || {
            let b = match fill.filter(|p| !p.is_empty()) {
                Some(fill) if stroke.is_empty() => fill.bounding_box(),
                Some(fill) => stroke.bounding_box().union(fill.bounding_box()),
                None => stroke.bounding_box(),
            };
            Rect::new(b.x0, b.y0, b.width(), b.height())
        };
        if let (Some(brush), Some(path)) = (brush, fill) {
            self.fill(path, rule, brush, bounds)
        }
        if let Some(pen) = pen {
            let thickness = pen.thickness();
            // A pen without a positive thickness has no outline to draw.
            if thickness.is_nan() || thickness <= 0. {
                return;
            }
            if let Some(brush) = pen.brush() {
                if let Some(paint) = solid_color(&*brush) {
                    self.queue_solid(
                        || Arc::new(NativePath(Geometry::widened(stroke, pen))),
                        paint,
                        brush.opacity(),
                        FillRule::NonZero,
                    );
                    return;
                }
                self.fill(
                    &Geometry::stroked(stroke, pen),
                    FillRule::NonZero,
                    &*brush,
                    || bounds().inflate(thickness / 2.),
                )
            }
        }
    }
}
impl IDrawingContextImpl for DrawingContext {
    fn transform(&self) -> Matrix {
        self.transform
    }
    fn set_transform(&mut self, m: Matrix) {
        self.transform = m
    }
    fn clear(&mut self, c: Color) {
        let [r, g, b, a] = color(c, 1.);
        let size = self.bitmap.pixel_size();
        self.bitmap.context(|ctx| unsafe {
            ffi::d2_clear(ctx, size.width as f64, size.height as f64, r, g, b, a)
        })
    }
    fn draw_color(&mut self, c: Color, mode: BitmapBlendingMode) {
        // Destination keeps what is already there, so nothing is composed.
        let Some(blend_code) = blend(mode) else {
            return;
        };
        let [r, g, b, a] = color(c, 1.);
        let size = self.bitmap.pixel_size();
        let (w, h) = (size.width as f64, size.height as f64);
        // Fast path for SourceOver (0), Source/Copy (17), and Plus/Add (27): fill directly with
        // the native D2D primitive blend mode instead of allocating 4 full-window offscreen
        // surfaces + 2 ID2D1Composite effects on every dirty-rect clear.
        if matches!(blend_code, 0 | 17 | 27) {
            let transform = std::mem::replace(&mut self.transform, Matrix::IDENTITY);
            let handled = if self.prepare() {
                self.bitmap.context(|ctx| unsafe {
                    ffi::d2_fill_rect_blend(ctx, 0., 0., w, h, r, g, b, a, blend_code) != 0
                })
            } else {
                true
            };
            self.transform = transform;
            if handled {
                return;
            }
        }
        // The fill covers the current clip whatever the transform is.
        let transform = std::mem::replace(&mut self.transform, Matrix::IDENTITY);
        if self.try_push_compositing_layer(mode, 1., Rect::new(0., 0., w, h)) {
            if self.prepare() {
                self.bitmap
                    .context(|ctx| unsafe { ffi::d2_clear(ctx, w, h, r, g, b, a) });
            }
            self.pop_compositing_layer();
        }
        self.transform = transform;
    }
    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, src: Rect, dst: Rect) {
        let converted = source
            .as_any()
            .downcast_ref::<crate::external_objects::SharedFrameBitmap>()
            .and_then(|f| f.bitmap());
        if source
            .as_any()
            .is::<crate::external_objects::SharedFrameBitmap>()
            && converted.is_none()
        {
            return;
        }
        let source: &dyn IBitmapImpl = converted.as_ref().map_or(source, |b| b as &dyn IBitmapImpl);
        let Some(bitmap) = Bitmap::from_impl(source) else {
            unsupported("foreign bitmap");
            return;
        };
        let options = self.options.last().copied().unwrap_or_default();
        // Destination keeps what is already there, so the bitmap is not drawn.
        let Some(mode) = blend(options.bitmap_blending_mode) else {
            return;
        };
        if !self.prepare() {
            return;
        }
        let aliased = (options.edge_mode == EdgeMode::Aliased) as i32;
        let interpolation = options.bitmap_interpolation_mode as i32;
        match mode {
            0 => bitmap.draw_to(&self.bitmap, src, dst, opacity),
            // Copy and add are blends of the bitmap primitive itself. The blend
            // is reset afterwards so that later primitives and layers stay source-over.
            17 | 27 => {
                self.bitmap.context(|c| unsafe {
                    ffi::d2_gpu_render_options(c, mode, aliased, interpolation)
                });
                bitmap.draw_to(&self.bitmap, src, dst, opacity);
                self.bitmap
                    .context(|c| unsafe { ffi::d2_gpu_render_options(c, 0, aliased, interpolation) });
            }
            // Every other mode is composed by a layer that holds only the bitmap.
            _ => {
                // These modes change the destination where the layer is transparent.
                // The blend has to end at the edge of the drawn rectangle.
                let bounded = matches!(mode, 18 | 19 | 22 | 24);
                if bounded {
                    self.push_clip(dst);
                }
                self.bitmap
                    .context(|c| unsafe { ffi::d2_begin_layer(c, 1., mode) });
                // The layer starts with default options: install the transform and
                // the sampling options again before the bitmap is drawn into it.
                if self.prepare() {
                    bitmap.draw_to(&self.bitmap, src, dst, opacity);
                }
                self.bitmap.context(|c| unsafe { ffi::d2_end_layer(c) });
                if bounded {
                    self.pop_clip();
                }
            }
        }
    }
    fn draw_bitmap_with_mask(
        &mut self,
        source: &dyn IBitmapImpl,
        mask: &dyn IBrush,
        bounds: Rect,
        dst: Rect,
    ) {
        self.push_opacity_mask(mask, bounds);
        let size = source.pixel_size();
        self.draw_bitmap(
            source,
            1.,
            Rect::new(0., 0., size.width as f64, size.height as f64),
            dst,
        );
        self.pop_opacity_mask()
    }
    fn draw_line(&mut self, pen: Option<&dyn IPen>, a: Point, b: Point) {
        if let Some(pen) = pen {
            let thickness = pen.thickness();
            if thickness.is_finite()
                && thickness > 0.
                && pen.dash_style().is_none()
                && pen.line_cap() == PenLineCap::Flat
            {
                if let Some(brush) = pen.brush() {
                    if let Some(paint) = solid_color(&*brush) {
                        if let Some(mut command) = self.command(8) {
                            command.params = color(paint, brush.opacity());
                            command.shape = [a.x, a.y, b.x, b.y, thickness, 0.];
                            self.bitmap.queue(command, None);
                            return;
                        }
                    }
                } else {
                    return;
                }
            }
        }
        let mut path = BezPath::new();
        path.move_to((a.x, a.y));
        path.line_to((b.x, b.y));
        self.shape(None, pen, &path, None, FillRule::NonZero)
    }
    fn draw_geometry(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        g: &dyn IGeometryImpl,
    ) {
        if let Some(g) = g.as_any().downcast_ref::<Geometry>() {
            if pen.is_none() {
                if let Some(brush) = brush {
                    if let Some(paint) = solid_color(brush) {
                        if let Some(native) = g.native_fill() {
                            self.queue_solid(|| native, paint, brush.opacity(), g.rule);
                        }
                        return;
                    }
                }
            }
            self.shape(brush, pen, &g.stroke, g.fill.as_ref(), g.rule)
        } else {
            unsupported("foreign geometry")
        }
    }
    fn draw_rectangle(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        r: RoundedRect,
        shadows: &BoxShadows,
    ) {
        for shadow in shadows.iter().filter(|s| !s.is_inset) {
            self.box_shadow_gpu(r, &shadow);
        }
        let mut path = None;
        if let Some(brush) = brush {
            if let Some(paint) = solid_color(brush) {
                if r.rect.width > 0. && r.rect.height > 0. && !r.is_rounded() {
                    if let Some(mut command) = self.command(5) {
                        command.params = color(paint, brush.opacity());
                        command.shape = [r.rect.x, r.rect.y, r.rect.right(), r.rect.bottom(), 0., 0.];
                        self.bitmap.queue(command, None);
                    }
                } else if r.rect.width > 0. && r.rect.height > 0. && r.is_uniform() {
                    let rx = r.radii_top_left.x.max(0.);
                    let ry = r.radii_top_left.y.max(0.);
                    let scale = 1.0_f64
                        .min(if rx > 0. { r.rect.width / (2. * rx) } else { 1. })
                        .min(if ry > 0. { r.rect.height / (2. * ry) } else { 1. });
                    if let Some(mut command) = self.command(6) {
                        command.params = color(paint, brush.opacity());
                        command.shape = [
                            r.rect.x,
                            r.rect.y,
                            r.rect.right(),
                            r.rect.bottom(),
                            rx * scale,
                            ry * scale,
                        ];
                        self.bitmap.queue(command, None);
                    }
                } else {
                    self.queue_solid(|| rounded_native(r), paint, brush.opacity(), FillRule::NonZero);
                }
            } else {
                let path = path.insert(rounded(r));
                self.shape(Some(brush), None, path, Some(path), FillRule::NonZero);
            }
        }
        for shadow in shadows.iter().filter(|s| s.is_inset) {
            self.box_shadow_gpu(r, &shadow);
        }
        if let Some(pen) = pen {
            let path = path.get_or_insert_with(|| rounded(r));
            self.shape(None, Some(pen), path, None, FillRule::NonZero);
        }
    }
    fn draw_region(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        region: &dyn IPlatformRenderInterfaceRegion,
    ) {
        for r in region.rects() {
            self.draw_rectangle(
                brush,
                pen,
                RoundedRect::from_rect(Rect::new(
                    r.left as f64,
                    r.top as f64,
                    (r.right - r.left) as f64,
                    (r.bottom - r.top) as f64,
                )),
                &BoxShadows::default(),
            )
        }
    }
    fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, r: Rect) {
        if pen.is_none() && r.width > 0. && r.height > 0. {
            if let Some(brush) = brush {
                if let Some(paint) = solid_color(brush) {
                    if let Some(mut command) = self.command(7) {
                        let rx = r.width * 0.5;
                        let ry = r.height * 0.5;
                        command.params = color(paint, brush.opacity());
                        command.shape = [r.x + rx, r.y + ry, rx, ry, 0., 0.];
                        self.bitmap.queue(command, None);
                    }
                    return;
                }
            } else {
                return;
            }
        }
        let g = Geometry::ellipse(r);
        self.draw_geometry(brush, pen, &*g)
    }
    fn draw_glyph_run(&mut self, brush: Option<&dyn IBrush>, run: &dyn IGlyphRunImpl) {
        let (Some(brush), Some(run)) = (brush, run.as_any().downcast_ref::<GlyphRun>()) else {
            return;
        };
        if let Some(solid) = brush
            .as_solid_color_brush()
            .filter(|_| run.simulations.is_empty())
        {
            self.queue_solid_glyph_run(solid.color(), brush.opacity(), run);
        } else {
            self.fill(run.outlines(), FillRule::NonZero, brush, || run.bounds)
        }
    }
    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        // A size that is not positive or is over the device limit gives a layer
        // without a surface: nothing is drawn into it and it draws nothing.
        Rc::new(Bitmap::new(size, Vector::new(96., 96.)))
    }
    fn prefers_bounded_effect_targets(&self) -> bool {
        // A layer pushed on this context is a texture of the size of the whole
        // target; the graph of an effect brush is evaluated in targets of the
        // size of the brush instead.
        true
    }
    fn push_clip(&mut self, r: Rect) {
        let Some(mut command) = self.command(0) else {
            self.push_geometry_clip(&*Geometry::new(BezPath::new(), FillRule::NonZero));
            return;
        };
        command.params = [r.x, r.y, r.width, r.height];
        self.bitmap.queue(command, None);
    }
    fn push_clip_rounded(&mut self, r: RoundedRect) {
        if !r.is_rounded() {
            self.push_clip(r.rect);
            return;
        }
        if let Some(mut command) = self.command(4) {
            let geometry = rounded_native(r);
            command.resource = geometry.0 .0;
            self.bitmap.queue(command, Some(DrawResource::Path(geometry)));
            return;
        }
        self.push_geometry_clip(&*Geometry::new(rounded(r), FillRule::NonZero))
    }
    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion) {
        // A single-rectangle dirty region stays in the deferred axis-aligned clip
        // stack without flushing the batch or allocating a geometry clip layer.
        let rects = region.rects();
        if let [r] = rects.as_slice() {
            self.push_clip(Rect::new(
                r.left as f64,
                r.top as f64,
                (r.right - r.left) as f64,
                (r.bottom - r.top) as f64,
            ));
            return;
        }
        let mut path = BezPath::new();
        for r in rects {
            path.extend(
                Geometry::rectangle(Rect::new(
                    r.left as f64,
                    r.top as f64,
                    (r.right - r.left) as f64,
                    (r.bottom - r.top) as f64,
                ))
                .stroke
                .elements()
                .iter()
                .copied(),
            )
        }
        self.push_geometry_clip(&*Geometry::new(path, FillRule::NonZero))
    }
    fn pop_clip(&mut self) {
        self.bitmap.queue(
            ffi::DrawCommand {
                kind: 1,
                ..Default::default()
            },
            None,
        );
    }
    fn push_layer(&mut self, _: Rect) {
        self.bitmap
            .context(|c| unsafe { ffi::d2_begin_layer(c, 1., 0) })
    }
    fn pop_layer(&mut self) {
        self.bitmap.context(|c| unsafe { ffi::d2_end_layer(c) })
    }
    fn try_push_compositing_layer(&mut self, b: BitmapBlendingMode, opacity: f64, bounds: Rect) -> bool {
        if ![bounds.x, bounds.y, bounds.width, bounds.height, opacity]
            .iter()
            .all(|value| value.is_finite())
            || bounds.width < 0.
            || bounds.height < 0.
            || !(0.0..=1.0).contains(&opacity)
        {
            return false;
        }
        if let Some(mode) = blend(b) {
            self.bitmap
                .context(|c| unsafe { ffi::d2_begin_layer(c, opacity, mode) });
            true
        } else {
            false
        }
    }
    fn pop_compositing_layer(&mut self) {
        self.pop_layer()
    }
    fn push_opacity(&mut self, opacity: f64, _: Option<Rect>) {
        self.bitmap
            .context(|c| unsafe { ffi::d2_begin_layer(c, opacity, 0) })
    }
    fn pop_opacity(&mut self) {
        self.pop_layer()
    }
    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) {
        self.push_layer(bounds);
        let mask = SharedBrush::from_brush(mask).or_else(|| {
            mask.fallback_color().and_then(|color| {
                SharedBrush::from_brush(&immutable::ImmutableSolidColorBrush::with_opacity(
                    color,
                    mask.opacity(),
                ))
            })
        });
        self.masks.push((mask, bounds, self.transform));
    }
    fn pop_opacity_mask(&mut self) {
        if let Some((brush, bounds, m)) = self.masks.pop() {
            let old = self.transform;
            self.transform = m;
            self.bitmap
                .context(|c| unsafe { ffi::d2_begin_layer(c, 1., 22) });
            if let Some(brush) = brush {
                self.fill(
                    &Geometry::rectangle(bounds).stroke,
                    FillRule::NonZero,
                    &brush,
                    || bounds,
                )
            } else {
                unsupported("opacity mask brush")
            }
            self.pop_layer();
            self.pop_layer();
            self.transform = old;
        }
    }
    fn push_geometry_clip(&mut self, g: &dyn IGeometryImpl) {
        if !self.prepare() {
            let empty = geometry::native(&BezPath::new());
            self.bitmap.context(|c| unsafe {
                ffi::d2_save(c);
                ffi::d2_clip(c, empty.0, 0);
            });
            return;
        }
        // The save is always made so that the pop stays balanced. A geometry
        // without a fill, such as a line, has no area and does not clip.
        self.bitmap.context(|c| unsafe { ffi::d2_save(c) });
        if let Some(g) = g.as_any().downcast_ref::<Geometry>() {
            if let Some(path) = g.native_fill() {
                self.bitmap.context(|c| unsafe {
                    ffi::d2_clip(c, path.0 .0, i32::from(g.rule == FillRule::EvenOdd))
                })
            }
        }
    }
    fn pop_geometry_clip(&mut self) {
        self.pop_clip()
    }
    fn push_render_options(&mut self, o: RenderOptions) {
        self.options
            .push(o.merge_with(self.options.last().copied().unwrap_or_default()))
    }
    fn pop_render_options(&mut self) {
        self.options.pop();
    }
    fn push_text_options(&mut self, o: TextOptions) {
        self.text_options
            .push(o.merge_with(self.text_options.last().copied().unwrap_or_default()))
    }
    fn pop_text_options(&mut self) {
        self.text_options.pop();
    }
    fn prefers_primitive_batches(&self) -> bool {
        true
    }
    fn draw_primitive_batches(&mut self, batches: &[ferroui_rendering_contracts::rendering::UiPrimitiveBatch<'_>]) {
        use ferroui_rendering_contracts::rendering::{
            rgba_f32_to_color, UiPrimitiveBatch, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
        };

        if batches.is_empty() {
            return;
        }
        let saved_transform = self.transform;
        for batch in batches {
            match batch {
                UiPrimitiveBatch::Quads(quads) => {
                    for quad in *quads {
                        let w = quad.bounds[2] as f64;
                        let h = quad.bounds[3] as f64;
                        if w <= 0. || h <= 0. {
                            continue;
                        }
                        self.transform = quad.matrix();
                        let clip = quad.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let rect = Rect::new(quad.bounds[0] as f64, quad.bounds[1] as f64, w, h);
                        let is_rounded = (quad.flags & UI_QUAD_IS_ROUNDED) != 0;
                        let c = quad.corner_radii;
                        let is_uniform = c[0] == c[1] && c[1] == c[2] && c[2] == c[3];
                        let opacity = quad.opacity as f64;

                        if (quad.flags & UI_QUAD_HAS_FILL) != 0 {
                            let paint = rgba_f32_to_color(quad.fill_rgba);
                            if !is_rounded {
                                if let Some(mut command) = self.command(5) {
                                    command.params = color(paint, opacity);
                                    command.shape = [rect.x, rect.y, rect.right(), rect.bottom(), 0., 0.];
                                    self.bitmap.queue(command, None);
                                }
                            } else if is_uniform {
                                let r = (c[0] as f64).max(0.);
                                let scale = 1.0_f64
                                    .min(if r > 0. { rect.width / (2. * r) } else { 1. })
                                    .min(if r > 0. { rect.height / (2. * r) } else { 1. });
                                if let Some(mut command) = self.command(6) {
                                    command.params = color(paint, opacity);
                                    command.shape = [
                                        rect.x,
                                        rect.y,
                                        rect.right(),
                                        rect.bottom(),
                                        r * scale,
                                        r * scale,
                                    ];
                                    self.bitmap.queue(command, None);
                                }
                            } else {
                                let rr = RoundedRect::new(
                                    rect,
                                    Vector::new(c[0] as f64, c[0] as f64),
                                    Vector::new(c[1] as f64, c[1] as f64),
                                    Vector::new(c[2] as f64, c[2] as f64),
                                    Vector::new(c[3] as f64, c[3] as f64),
                                );
                                self.queue_solid(|| rounded_native(rr), paint, opacity, FillRule::NonZero);
                            }
                        }

                        if (quad.flags & UI_QUAD_HAS_BORDER) != 0 && quad.border_width > 0. {
                            let paint = rgba_f32_to_color(quad.border_rgba);
                            if !is_rounded {
                                if let Some(mut command) = self.command(9) {
                                    command.params = color(paint, opacity);
                                    command.shape = [
                                        rect.x,
                                        rect.y,
                                        rect.right(),
                                        rect.bottom(),
                                        quad.border_width as f64,
                                        0.,
                                    ];
                                    self.bitmap.queue(command, None);
                                }
                            } else if is_uniform {
                                let r = (c[0] as f64).max(0.);
                                let scale = 1.0_f64
                                    .min(if r > 0. { rect.width / (2. * r) } else { 1. })
                                    .min(if r > 0. { rect.height / (2. * r) } else { 1. });
                                if let Some(mut command) = self.command(10) {
                                    command.params = color(paint, opacity);
                                    command.shape = [
                                        rect.x,
                                        rect.y,
                                        rect.right(),
                                        rect.bottom(),
                                        r * scale,
                                        r * scale,
                                    ];
                                    command.shift = quad.border_width as f64;
                                    self.bitmap.queue(command, None);
                                }
                            } else {
                                let rr = RoundedRect::new(
                                    rect,
                                    Vector::new(c[0] as f64, c[0] as f64),
                                    Vector::new(c[1] as f64, c[1] as f64),
                                    Vector::new(c[2] as f64, c[2] as f64),
                                    Vector::new(c[3] as f64, c[3] as f64),
                                );
                                let pen = immutable::ImmutablePen::with_brush(
                                    Some(Rc::new(immutable::ImmutableSolidColorBrush::with_opacity(paint, opacity))),
                                    quad.border_width as f64,
                                );
                                let path = rounded(rr);
                                self.shape(None, Some(&pen), &path, None, FillRule::NonZero);
                            }
                        }

                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::GlyphRuns { items, .. } => {
                    for item in *items {
                        self.transform = item.transform;
                        let clip = item.local_clip;
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        if let (Some(brush), Some(run)) =
                            (item.foreground, item.glyph_run.as_any().downcast_ref::<GlyphRun>())
                        {
                            if let Some(solid) = brush
                                .as_solid_color_brush()
                                .filter(|_| run.simulations.is_empty())
                            {
                                self.queue_solid_glyph_run(solid.color(), brush.opacity(), run);
                            } else {
                                self.fill(run.outlines(), FillRule::NonZero, brush, || run.bounds);
                            }
                        } else if let Some(run) = item.glyph_run.as_any().downcast_ref::<GlyphRun>() {
                            if run.simulations.is_empty() {
                                self.queue_solid_glyph_run(
                                    rgba_f32_to_color(item.header.color_rgba),
                                    1.0,
                                    run,
                                );
                            } else {
                                let brush = immutable::ImmutableSolidColorBrush::new(rgba_f32_to_color(
                                    item.header.color_rgba,
                                ));
                                self.fill(run.outlines(), FillRule::NonZero, &brush, || run.bounds);
                            }
                        }
                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::Sprites { items, .. } => {
                    let options = self.options.last().copied().unwrap_or_default();
                    let source_over = blend(options.bitmap_blending_mode) == Some(0);
                    let mut i = 0usize;
                    let mut staged: Vec<ffi::SpriteBatchItem> = Vec::new();
                    while i < items.len() {
                        let first = &items[i];
                        let is_shared = first
                            .bitmap
                            .as_any()
                            .is::<crate::external_objects::SharedFrameBitmap>();
                        let candidate = if source_over && !is_shared && first.local_clip.is_none() {
                            Bitmap::from_impl(first.bitmap)
                        } else {
                            None
                        };
                        if let Some(bmp) = candidate {
                            staged.clear();
                            let mut j = i;
                            while j < items.len() {
                                let item = &items[j];
                                if item.local_clip.is_some()
                                    || item
                                        .bitmap
                                        .as_any()
                                        .is::<crate::external_objects::SharedFrameBitmap>()
                                {
                                    break;
                                }
                                let Some(next_bmp) = Bitmap::from_impl(item.bitmap) else {
                                    break;
                                };
                                if !bmp.ptr_eq(next_bmp) {
                                    break;
                                }
                                let m = item.transform;
                                if (m.m11 * m.m22 - m.m12 * m.m21).abs() >= 1e-15 {
                                    staged.push(ffi::SpriteBatchItem {
                                        src: [
                                            item.source_rect.x as f32,
                                            item.source_rect.y as f32,
                                            item.source_rect.width as f32,
                                            item.source_rect.height as f32,
                                        ],
                                        dst: [
                                            item.dest_rect.x as f32,
                                            item.dest_rect.y as f32,
                                            item.dest_rect.width as f32,
                                            item.dest_rect.height as f32,
                                        ],
                                        matrix: [
                                            (m.m11 * self.scale.x) as f32,
                                            (m.m12 * self.scale.y) as f32,
                                            (m.m21 * self.scale.x) as f32,
                                            (m.m22 * self.scale.y) as f32,
                                            (m.m31 * self.scale.x) as f32,
                                            (m.m32 * self.scale.y) as f32,
                                        ],
                                        opacity: item.opacity as f32,
                                        _pad: 0.0,
                                    });
                                }
                                j += 1;
                            }
                            if !staged.is_empty() {
                                self.transform = Matrix::IDENTITY;
                                if self.prepare() {
                                    bmp.draw_sprite_batch_to(&self.bitmap, &staged);
                                }
                            }
                            i = j;
                            continue;
                        }
                        self.transform = first.transform;
                        let clip = first.local_clip;
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        self.draw_bitmap(
                            first.bitmap,
                            first.opacity,
                            first.source_rect,
                            first.dest_rect,
                        );
                        if clip.is_some() {
                            self.pop_clip();
                        }
                        i += 1;
                    }
                }
                UiPrimitiveBatch::Shadows(shadows) => {
                    for shadow in *shadows {
                        self.transform = shadow.matrix();
                        let clip = shadow.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let rect = Rect::new(
                            shadow.bounds[0] as f64,
                            shadow.bounds[1] as f64,
                            shadow.bounds[2] as f64,
                            shadow.bounds[3] as f64,
                        );
                        let c = shadow.corner_radii;
                        let rr = RoundedRect::new(
                            rect,
                            Vector::new(c[0] as f64, c[0] as f64),
                            Vector::new(c[1] as f64, c[1] as f64),
                            Vector::new(c[2] as f64, c[2] as f64),
                            Vector::new(c[3] as f64, c[3] as f64),
                        );
                        let box_shadow = BoxShadow {
                            offset_x: shadow.offset[0] as f64,
                            offset_y: shadow.offset[1] as f64,
                            blur: shadow.blur_radius as f64,
                            spread: shadow.spread as f64,
                            color: rgba_f32_to_color(shadow.color_rgba),
                            is_inset: shadow.is_inset.as_bool(),
                        };
                        self.box_shadow_gpu(rr, &box_shadow);
                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
            }
        }
        self.transform = saved_transform;
    }
    fn as_drawing_context_impl_with_effects(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        Some(self)
    }
    fn as_drawing_context_impl_with_layer_effects(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> {
        Some(self)
    }
    fn as_drawing_context_with_acrylic_like_support(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextWithAcrylicLikeSupport> {
        Some(self)
    }
    #[cfg(feature = "media3d")]
    fn as_drawing_context_impl_with_scene_3d(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextImplWithScene3D> {
        Some(self)
    }
    fn get_feature(&mut self, _: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn dispose(&mut self) {
        if !self.disposed {
            self.disposed = true;
            self.bitmap.context(|c| unsafe { ffi::d2_restore(c) });
            self.bitmap.finished();
            if let Some(f) = self.finished.take() {
                f()
            }
        }
    }
}
impl Drop for DrawingContext {
    fn drop(&mut self) {
        self.dispose()
    }
}

#[cfg(feature = "media3d")]
impl IDrawingContextImplWithScene3D for DrawingContext {
    fn draw_scene_3d(&mut self, frame: &ferroui_rendering_contracts::rendering::scene3d::Scene3DFrame) -> bool {
        let bounds = frame.bounds;
        if !bounds.width.is_finite()
            || !bounds.height.is_finite()
            || bounds.width <= 0.0
            || bounds.height <= 0.0
        {
            return true;
        }
        let options = self.options.last().copied().unwrap_or_default();
        let Some(mode) = blend(options.bitmap_blending_mode) else {
            return true;
        };
        if !self.prepare() {
            return true;
        }
        let m = self.transform;
        let device = Matrix::new(
            m.m11 * self.scale.x,
            m.m12 * self.scale.y,
            m.m21 * self.scale.x,
            m.m22 * self.scale.y,
            m.m31 * self.scale.x,
            m.m32 * self.scale.y,
        );
        let antialiased = options.edge_mode != EdgeMode::Aliased;
        let aliased = (!antialiased) as i32;
        let interpolation = options.bitmap_interpolation_mode as i32;
        match mode {
            0 => crate::scene3d::draw_scene_3d(&self.bitmap, device, bounds, antialiased, &frame.scene),
            17 | 27 => {
                self.bitmap.context(|c| unsafe {
                    ffi::d2_gpu_render_options(c, mode, aliased, interpolation);
                });
                let drawn = crate::scene3d::draw_scene_3d(
                    &self.bitmap,
                    device,
                    bounds,
                    antialiased,
                    &frame.scene,
                );
                self.bitmap.context(|c| unsafe {
                    ffi::d2_gpu_render_options(c, 0, aliased, interpolation);
                });
                drawn
            }
            _ => {
                let bounded = matches!(mode, 18 | 19 | 22 | 24);
                if bounded {
                    self.push_clip(bounds);
                }
                self.bitmap
                    .context(|c| unsafe { ffi::d2_begin_layer(c, 1., mode) });
                let drawn = if self.prepare() {
                    crate::scene3d::draw_scene_3d(
                        &self.bitmap,
                        device,
                        bounds,
                        antialiased,
                        &frame.scene,
                    )
                } else {
                    true
                };
                self.bitmap.context(|c| unsafe { ffi::d2_end_layer(c) });
                if bounded {
                    self.pop_clip();
                }
                drawn
            }
        }
    }
}
