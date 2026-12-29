use crate::{
    bitmap::Bitmap,
    ffi,
    fonts::{NativeFont, Typeface},
    geometry::{self, Geometry},
};
use ferroui_rendering_contracts::{
    media::{imaging::BitmapBlendingMode, *},
    platform::*,
    Matrix, PixelSize, Point, Rect, RoundedRect, Vector,
};
use kurbo::{BezPath, Shape};
use std::{
    any::{Any, TypeId},
    rc::Rc,
    sync::Arc,
};
#[cfg(feature = "metal")]
#[path = "effects.rs"]
mod effects;
#[cfg(feature = "metal")]
pub(crate) fn trim_caches() {
    effects::trim_caches();
    #[cfg(feature = "media3d")]
    crate::scene3d::trim_caches();
}
#[cfg(feature = "metal")]
#[path = "tiles.rs"]
mod tiles;

pub(crate) fn unsupported(feature: &'static str) {
    static WARNED: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut warned = WARNED.lock().unwrap();
    if !warned.contains(&feature) {
        eprintln!("Quartz prototype: unsupported {feature}");
        warned.push(feature)
    }
}
pub struct GlyphRun {
    pub font: Arc<NativeFont>,
    simulations: FontSimulations,
    pub size: f64,
    pub origin: Point,
    pub ids: Vec<u16>,
    pub positions: Vec<f64>,
    /// The outlines of the glyphs placed, made the first time they are asked for: drawing
    /// through the native glyph path never asks for them.
    outlines: std::sync::OnceLock<BezPath>,
    #[cfg(feature = "metal")]
    color_indices: std::sync::OnceLock<Vec<usize>>,
    pub bounds: Rect,
}
impl GlyphRun {
    pub fn new(
        face: &GlyphTypeface,
        size: f64,
        glyphs: &[text_formatting::GlyphInfo],
        origin: Point,
    ) -> Self {
        let simulations = face.platform_typeface().font_simulations() | face.font_simulations();
        let font = face
            .platform_typeface()
            .as_any()
            .downcast_ref::<Typeface>()
            .expect("Quartz typeface")
            .font
            .clone();
        let mut ids = Vec::with_capacity(glyphs.len());
        let mut positions = Vec::with_capacity(glyphs.len() * 2);
        let mut x = origin.x;
        for g in glyphs {
            ids.push(g.glyph_index);
            positions.extend([x + g.glyph_offset.x, origin.y + g.glyph_offset.y]);
            x += g.glyph_advance;
        }
        let mut ink: Option<kurbo::Rect> = None;
        if simulations.is_empty() {
            font.metrics.get_batch(
                size,
                &ids,
                |glyph| unsafe {
                    let mut b = [0.0; 4];
                    ffi::q_glyph_bounds(font.raw(), glyph, size, b.as_mut_ptr());
                    b
                },
                |i, b| {
                    if b.iter().all(|v| v.is_finite()) && b[2] > 0.0 && b[3] > 0.0 {
                        let px = positions[i * 2];
                        let py = positions[i * 2 + 1];
                        let r = kurbo::Rect::new(px + b[0], py + b[1], px + b[0] + b[2], py + b[1] + b[3]);
                        ink = Some(ink.map_or(r, |old| old.union(r)));
                    }
                },
            );
        } else {
            for (i, &glyph) in ids.iter().enumerate() {
                let shape = font.shapes.get(size, simulations, glyph, || {
                    glyph_shape(&font, glyph, size, simulations)
                });
                let px = positions[i * 2];
                let py = positions[i * 2 + 1];
                let b = shape.bounds;
                if b.iter().all(|v| v.is_finite()) && b[2] > 0.0 && b[3] > 0.0 {
                    let r = kurbo::Rect::new(px + b[0], py + b[1], px + b[0] + b[2], py + b[1] + b[3]);
                    ink = Some(ink.map_or(r, |old| old.union(r)));
                }
                if let Some((_, Some(ob))) = shape.outline {
                    let r = ob + kurbo::Vec2::new(px, py);
                    ink = Some(ink.map_or(r, |old| old.union(r)));
                }
            }
        }
        let b = ink.unwrap_or_default();
        let bounds = Rect::new(b.x0, b.y0, b.width(), b.height());
        Self {
            font,
            simulations,
            size,
            origin,
            ids,
            positions,
            outlines: std::sync::OnceLock::new(),
            #[cfg(feature = "metal")]
            color_indices: std::sync::OnceLock::new(),
            bounds,
        }
    }

    /// The outlines of the glyphs placed.
    pub fn outlines(&self) -> &BezPath {
        self.outlines.get_or_init(|| {
            let mut outlines = BezPath::new();
            for (i, &glyph) in self.ids.iter().enumerate() {
                let shape = self.font.shapes.get(self.size, self.simulations, glyph, || {
                    glyph_shape(&self.font, glyph, self.size, self.simulations)
                });
                if let Some((outline, _)) = shape.outline {
                    let px = self.positions[i * 2];
                    let py = self.positions[i * 2 + 1];
                    outlines.extend((kurbo::Affine::translate((px, py)) * &*outline).elements().iter().copied());
                }
            }
            outlines
        })
    }

    #[cfg(feature = "metal")]
    fn color_indices(&self) -> &[usize] {
        self.color_indices.get_or_init(|| {
            let mut indices = Vec::new();
            for (i, &glyph) in self.ids.iter().enumerate() {
                let shape = self.font.shapes.get(self.size, self.simulations, glyph, || {
                    glyph_shape(&self.font, glyph, self.size, self.simulations)
                });
                let b = shape.bounds;
                let inked = b.iter().all(|v| v.is_finite()) && b[2] > 0.0 && b[3] > 0.0;
                if shape.outline.is_none() && inked {
                    indices.push(i);
                }
            }
            indices
        })
    }
}

/// The ink bounds and the outline of `glyph` of `font` at `size` with `simulations`.
fn glyph_shape(font: &NativeFont, glyph: u16, size: f64, simulations: FontSimulations) -> crate::fonts::GlyphShape {
    unsafe {
        let mut bounds = [0.0; 4];
        ffi::q_glyph_bounds(font.raw(), glyph, size, bounds.as_mut_ptr());
        let raw = ffi::q_glyph_path(font.raw(), glyph, size);
        let outline = (!raw.is_null()).then(|| {
            let path = ffi::Owned::new(raw);
            let mut outline = geometry::from_native(path.0);
            if simulations.contains(FontSimulations::Oblique) {
                outline = kurbo::Affine::new([1., 0., -0.2, 1., 0., 0.]) * outline;
            }
            if simulations.contains(FontSimulations::Bold) {
                let raw = geometry::native(&outline);
                let stroke = ffi::Owned::new(ffi::q_stroke(raw.0, size / 24., 1, 1, 10., std::ptr::null(), 0, 0.));
                let union = ffi::q_combine(raw.0, stroke.0, 0, 0, 0);
                if !union.is_null() {
                    outline = geometry::from_native(ffi::Owned::new(union).0);
                }
            }
            let bounds = (!outline.elements().is_empty()).then(|| outline.bounding_box());
            (Arc::new(outline), bounds)
        });
        crate::fonts::GlyphShape { bounds, outline }
    }
}
#[cfg(feature = "metal")]
impl DrawingContext {
    fn draw_color_glyphs(&mut self, brush: &dyn IBrush, run: &GlyphRun, shift: f64) {
        let color_indices = run.color_indices();
        if color_indices.is_empty() || !self.prepare() {
            return;
        }
        let ids: Vec<_> = color_indices.iter().map(|i| run.ids[*i]).collect();
        let positions: Vec<_> = color_indices
            .iter()
            .flat_map(|i| [run.positions[*i * 2], run.positions[*i * 2 + 1] + shift])
            .collect();
        let bounds = run.bounds.translate(Vector::new(0., shift));
        self.push_layer(bounds);
        self.bitmap.context(|c| unsafe {
            ffi::q_save(c);
            #[cfg(feature = "metal")]
            ffi::qm_text_options(
                c,
                native_hinting(self.text_options.last().copied().unwrap_or_default().text_hinting_mode),
            );
            ffi::q_glyphs(
                c,
                run.font.raw(),
                run.size,
                ids.as_ptr(),
                positions.as_ptr(),
                ids.len(),
                1.,
                1.,
                1.,
                1.,
            );
            ffi::q_restore(c);
        });
        // A color font keeps its intrinsic RGB. The brush supplies only alpha,
        // including gradient stops, tiling and opacity. Pad the mask geometry
        // for raster coverage while keeping paint coordinates at the run bounds.
        self.bitmap
            .context(|c| unsafe { ffi::q_begin_layer(c, 1., 22) });
        self.invalidate_prepared();
        self.fill(
            &Geometry::rectangle(bounds.inflate(2.)).stroke,
            FillRule::NonZero,
            brush,
            bounds,
        );
        self.pop_layer();
        self.pop_layer();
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
        if !lower.is_finite() || !upper.is_finite() || upper <= lower || self.outlines().is_empty() {
            return vec![];
        }
        let path = geometry::native(
            &(kurbo::Affine::translate((-self.origin.x, -self.origin.y)) * self.outlines().clone()),
        );
        let bytes = unsafe {
            ffi::Owned::new(ffi::q_path_intercepts(path.0, lower as f64, upper as f64)).bytes()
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
    p.move_to((b.x + tl.x, b.y));
    p.line_to((b.right() - tr.x, b.y));
    p.curve_to(
        (b.right() - tr.x + k * tr.x, b.y),
        (b.right(), b.y + tr.y - k * tr.y),
        (b.right(), b.y + tr.y),
    );
    p.line_to((b.right(), b.bottom() - br.y));
    p.curve_to(
        (b.right(), b.bottom() - br.y + k * br.y),
        (b.right() - br.x + k * br.x, b.bottom()),
        (b.right() - br.x, b.bottom()),
    );
    p.line_to((b.x + bl.x, b.bottom()));
    p.curve_to(
        (b.x + bl.x - k * bl.x, b.bottom()),
        (b.x, b.bottom() - bl.y + k * bl.y),
        (b.x, b.bottom() - bl.y),
    );
    p.line_to((b.x, b.y + tl.y));
    p.curve_to(
        (b.x, b.y + tl.y - k * tl.y),
        (b.x + tl.x - k * tl.x, b.y),
        (b.x + tl.x, b.y),
    );
    p.close_path();
    p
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
    #[cfg(not(feature = "metal"))]
    state_depth: usize,
    masks: Vec<(Option<SharedBrush>, Rect, Matrix)>,
    options: Vec<RenderOptions>,
    text_options: Vec<TextOptions>,
    #[cfg(feature = "metal")]
    prepared: std::cell::Cell<Option<(Matrix, i32, i32, i32)>>,
    #[cfg(feature = "metal")]
    effects: Vec<effects::State>,
    #[cfg(feature = "metal")]
    pixels: Vec<effects::PixelState>,
}
impl DrawingContext {
    /// Whether the baseline of a run with the text options `text` is moved onto a row of device
    /// pixels: while the text is upright, unless the options turn it off, and with unspecified
    /// options not under a scale below one, as in the other backends (#2217).
    #[cfg(feature = "metal")]
    fn snaps_baseline(&self, text: TextOptions) -> bool {
        let (t, x, y) = (&self.transform, self.scale.x, self.scale.y);
        t.m12 == 0.
            && t.m21 == 0.
            && text
                .for_device_transform((t.m11 * x) as f32, (t.m12 * y) as f32, (t.m21 * x) as f32, (t.m22 * y) as f32)
                .baseline_pixel_alignment
                != BaselinePixelAlignment::Unaligned
    }

    /// Saves the state and clips to `rect` with corners of `radii` as a coverage function of the
    /// renderer's shaders, without a mask (desktop-performance.md section 9.19). Returns `false`,
    /// with nothing saved, when the renderer cannot (another clip is in effect, the transform
    /// turns the axes, no Metal renderer): the caller clips with the geometry.
    fn push_analytic_clip(&mut self, rect: Rect, radii: Vector) -> bool {
        if !self.prepare() {
            return false;
        }
        let values = [rect.x, rect.y, rect.width, rect.height, radii.x, radii.y];
        let mut applied = false;
        self.bitmap.context(|c| unsafe {
            ffi::q_save(c);
            applied = ffi::q_clip_rounded(c, values.as_ptr()) != 0;
            if !applied {
                ffi::q_restore(c);
            }
        });
        #[cfg(not(feature = "metal"))]
        if applied {
            self.state_depth += 1;
        }
        applied
    }

    #[cfg(not(feature = "metal"))]
    pub(crate) fn can_blit_replace(&self, size: PixelSize) -> bool {
        self.bitmap.pixel_size() == size
            && self.transform == Matrix::IDENTITY
            && self.scale == Vector::new(1., 1.)
            && self.state_depth == 0
            && self.options.is_empty()
    }

    #[cfg(not(feature = "metal"))]
    pub(crate) fn bitmap(&self) -> &Bitmap {
        &self.bitmap
    }

    pub fn new(bitmap: Bitmap, scaled: bool, finished: Option<Box<dyn FnOnce()>>) -> Self {
        let dpi = IBitmapImpl::dpi(&bitmap);
        bitmap.context(|c| unsafe { ffi::q_save(c) });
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
            #[cfg(not(feature = "metal"))]
            state_depth: 0,
            masks: Vec::new(),
            options: Vec::new(),
            text_options: Vec::new(),
            #[cfg(feature = "metal")]
            prepared: std::cell::Cell::new(None),
            #[cfg(feature = "metal")]
            effects: Vec::new(),
            #[cfg(feature = "metal")]
            pixels: Vec::new(),
        }
    }
    #[cfg(feature = "metal")]
    #[inline]
    fn invalidate_prepared(&self) {
        self.prepared.set(None);
    }
    fn prepare(&self) -> bool {
        let m = self.transform;
        // Never install a singular CTM: resetting it with its inverse would
        // poison subsequent draws in the same native context.
        if (m.m11 * m.m22 - m.m12 * m.m21).abs() < 1e-15 {
            return false;
        }
        #[cfg(not(feature = "metal"))]
        self.bitmap.context(|c| unsafe {
            ffi::q_set_transform(
                c,
                m.m11,
                m.m12,
                m.m21,
                m.m22,
                m.m31,
                m.m32,
                self.scale.x,
                self.scale.y,
            )
        });
        #[cfg(feature = "metal")]
        {
            let options = self.options.last().copied().unwrap_or_default();
            let blend_mode = blend(options.bitmap_blending_mode).unwrap_or(28);
            let aliased = (options.edge_mode == EdgeMode::Aliased) as i32;
            let interpolation = options.bitmap_interpolation_mode as i32;
            let key = (m, blend_mode, aliased, interpolation);
            if self.prepared.get() == Some(key) {
                return true;
            }
            let matrix = [
                m.m11,
                m.m12,
                m.m21,
                m.m22,
                m.m31,
                m.m32,
                self.scale.x,
                self.scale.y,
            ];
            self.bitmap.context(|c| unsafe {
                ffi::qm_prepare(c, matrix.as_ptr(), blend_mode, aliased, interpolation)
            });
            self.prepared.set(Some(key));
        }
        true
    }
    #[cfg(not(feature = "metal"))]
    fn begin_layer_cpu(&mut self, opacity: f64, mode: i32, bounds: Option<Rect>) {
        self.state_depth += 1;
        if let Some(bounds) = bounds.filter(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.
                && r.height > 0.
        }) {
            if self.prepare() {
                self.bitmap.context(|c| unsafe {
                    ffi::q_begin_layer_rect(
                        c,
                        opacity,
                        mode,
                        bounds.x,
                        bounds.y,
                        bounds.width,
                        bounds.height,
                    )
                });
                return;
            }
        }
        self.bitmap
            .context(|c| unsafe { ffi::q_begin_layer(c, opacity, mode) });
    }
    #[cfg(feature = "metal")]
    fn begin_layer(&self, opacity: f64, mode: i32, bounds: Option<Rect>) {
        if let Some(bounds) = bounds.filter(|r| r.width > 0. && r.height > 0.) {
            self.prepare();
            let rect = [bounds.x, bounds.y, bounds.width, bounds.height];
            self.bitmap.context(|c| unsafe {
                ffi::qm_begin_layer_bounds(c, opacity, mode, rect.as_ptr())
            });
        } else {
            self.bitmap
                .context(|c| unsafe { ffi::q_begin_layer(c, opacity, mode) });
        }
        self.invalidate_prepared();
    }
    fn fill(&mut self, path: &BezPath, rule: FillRule, brush: &dyn IBrush, bounds: Rect) {
        if !self.prepare() {
            return;
        }
        let native = geometry::native(path);
        let opacity = brush.opacity();
        if let Some(solid) = brush.as_solid_color_brush() {
            let [r, g, b, a] = color(solid.color(), opacity);
            self.bitmap.context(|c| unsafe {
                ffi::q_fill(
                    c,
                    native.0,
                    i32::from(rule == FillRule::EvenOdd),
                    r,
                    g,
                    b,
                    a,
                )
            });
            return;
        }
        self.bitmap.context(|c| unsafe {
            ffi::q_save(c);
            ffi::q_clip(c, native.0, i32::from(rule == FillRule::EvenOdd))
        });
        self.paint_clipped_brush(brush, bounds);
        self.bitmap.context(|c| unsafe { ffi::q_restore(c) });
    }
    /// Paints a non-solid brush inside the active native clip (caller owns `q_save`/`q_restore`).
    fn paint_clipped_brush(&mut self, brush: &dyn IBrush, bounds: Rect) {
        let opacity = brush.opacity();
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
                return;
            }
            self.bitmap.context(|c| unsafe {
                ffi::q_set_transform(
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
            #[cfg(feature = "metal")]
            self.bitmap.context(|c| unsafe {
                ffi::qm_gradient_options(c, gradient.spread_method() as i32, 1., 0.)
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
                        ffi::q_gradient(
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
                    #[cfg(feature = "metal")]
                    self.bitmap.context(|c| unsafe {
                        ffi::qm_gradient_options(
                            c,
                            gradient.spread_method() as i32,
                            radius / g.radius_y().to_value(bounds.height).abs().max(1e-12),
                            0.,
                        )
                    });
                    self.bitmap.context(|c| unsafe {
                        ffi::q_gradient(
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
                    #[cfg(feature = "metal")]
                    {
                        let center = g.center().to_pixels_rect(bounds);
                        self.bitmap.context(|c| unsafe {
                            ffi::qm_gradient_options(
                                c,
                                gradient.spread_method() as i32,
                                1.,
                                g.angle(),
                            );
                            ffi::q_gradient(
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
                    #[cfg(not(feature = "metal"))]
                    {
                        let _ = g;
                        unsupported("conic gradient");
                    }
                }
            }
        } else if let Some(image) = brush.as_image_brush() {
            #[cfg(feature = "metal")]
            if let Some(bitmap) = image.source().and_then(|s| s.get_bitmap()) {
                self.tile_brush(image, &*bitmap, bounds);
            }
            #[cfg(not(feature = "metal"))]
            {
                if let Some(bitmap) = image.source().and_then(|s| s.get_bitmap()) {
                    let source_size = bitmap.pixel_size().to_size_with_dpi(bitmap.dpi().x);
                    let calc = ferroui_rendering_contracts::rendering::utilities::TileBrushCalculator::from_brush(
                        image,
                        source_size,
                        bounds.size(),
                    );
                    let d = calc.destination_rect();
                    let src = calc.source_rect();
                    let dpi = bitmap.dpi();
                    self.draw_bitmap(
                        &*bitmap,
                        opacity,
                        Rect::new(
                            src.x * dpi.x / 96.,
                            src.y * dpi.y / 96.,
                            src.width * dpi.x / 96.,
                            src.height * dpi.y / 96.,
                        ),
                        Rect::new(bounds.x + d.x, bounds.y + d.y, d.width, d.height),
                    );
                }
            }
        } else if let Some(scene) = brush.as_scene_brush() {
            #[cfg(feature = "metal")]
            self.scene_brush(scene, bounds);
            #[cfg(not(feature = "metal"))]
            if let Some(content) = scene.create_content() {
                content.render(self, None);
                content.dispose();
            }
        } else {
            unsupported("brush")
        }
    }
    fn shape(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        stroke: &BezPath,
        fill: Option<&BezPath>,
        rule: FillRule,
    ) {
        if brush.is_none() && pen.is_none() {
            return;
        }
        if pen.is_none() && brush.is_some_and(|b| b.as_solid_color_brush().is_some()) {
            if let (Some(brush), Some(path)) = (brush, fill) {
                self.fill(path, rule, brush, Rect::default());
            }
            return;
        }
        let b = match fill.filter(|p| !p.is_empty()) {
            Some(fill) if stroke.is_empty() => fill.bounding_box(),
            Some(fill) => stroke.bounding_box().union(fill.bounding_box()),
            None => stroke.bounding_box(),
        };
        let bounds = Rect::new(b.x0, b.y0, b.width(), b.height());
        if let (Some(brush), Some(path)) = (brush, fill) {
            self.fill(path, rule, brush, bounds)
        }
        if let Some(pen) = pen {
            if let Some(brush) = pen.brush() {
                self.fill(
                    &Geometry::stroked(stroke, pen),
                    FillRule::NonZero,
                    &*brush,
                    bounds,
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
            ffi::q_clear(ctx, size.width as f64, size.height as f64, r, g, b, a)
        })
    }
    fn draw_color(&mut self, c: Color, mode: BitmapBlendingMode) {
        // Destination keeps what is already there, so nothing is composed.
        if blend(mode).is_none() {
            return;
        }
        let [r, g, b, a] = color(c, 1.);
        let size = self.bitmap.pixel_size();
        let (w, h) = (size.width as f64, size.height as f64);
        // The fill covers the current clip whatever the transform is.
        let transform = std::mem::replace(&mut self.transform, Matrix::IDENTITY);
        if self.try_push_compositing_layer(mode, 1., Rect::new(0., 0., w, h)) {
            if self.prepare() {
                self.bitmap
                    .context(|ctx| unsafe { ffi::q_clear(ctx, w, h, r, g, b, a) });
            }
            self.pop_compositing_layer();
        }
        self.transform = transform;
    }
    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, src: Rect, dst: Rect) {
        #[cfg(feature = "metal")]
        let converted = source
            .as_any()
            .downcast_ref::<crate::external_objects::SharedFrameBitmap>()
            .and_then(|f| f.bitmap());
        #[cfg(feature = "metal")]
        if source
            .as_any()
            .is::<crate::external_objects::SharedFrameBitmap>()
            && converted.is_none()
        {
            return; // A retired producer frame must not be rendered.
        }
        #[cfg(feature = "metal")]
        let source: &dyn IBitmapImpl = converted.as_ref().map_or(source, |b| b as &dyn IBitmapImpl);
        let Some(bitmap) = Bitmap::from_impl(source) else {
            unsupported("foreign bitmap");
            return;
        };
        if !self.prepare() {
            return;
        }
        bitmap.draw_to(&self.bitmap, src, dst, opacity)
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
        let g = g
            .as_any()
            .downcast_ref::<Geometry>()
            .expect("Quartz drawing requires Quartz geometry");
        #[cfg(feature = "metal")]
        {
            let fill_handled = match brush {
                None => true,
                Some(b) => {
                    if let Some(solid) = b.as_solid_color_brush() {
                        if let Some(path) = g.native_fill() {
                            if self.prepare() {
                                let [r, green, bl, a] = color(solid.color(), b.opacity());
                                self.bitmap.context(|c| unsafe {
                                    ffi::q_fill(
                                        c,
                                        path,
                                        i32::from(g.rule == FillRule::EvenOdd),
                                        r,
                                        green,
                                        bl,
                                        a,
                                    )
                                });
                            }
                        }
                        true
                    } else {
                        false
                    }
                }
            };
            let stroke_handled = match pen {
                None => true,
                Some(p) => match p.brush() {
                    None => true,
                    Some(b) => {
                        if let Some(solid) = b.as_solid_color_brush() {
                            if let Some(path) = g.native_stroke(p) {
                                if self.prepare() {
                                    let [r, green, bl, a] = color(solid.color(), b.opacity());
                                    self.bitmap.context(|c| unsafe {
                                        ffi::q_fill(c, path, 0, r, green, bl, a)
                                    });
                                }
                            }
                            true
                        } else {
                            false
                        }
                    }
                },
            };
            if fill_handled && stroke_handled {
                return;
            }
            if fill_handled && !stroke_handled {
                self.shape(None, pen, &g.stroke, None, g.rule);
                return;
            }
            if !fill_handled && stroke_handled {
                self.shape(brush, None, &g.stroke, g.fill.as_ref(), g.rule);
                return;
            }
        }
        self.shape(brush, pen, &g.stroke, g.fill.as_ref(), g.rule)
    }
    fn draw_rectangle(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        r: RoundedRect,
        shadows: &BoxShadows,
    ) {
        #[cfg(feature = "metal")]
        {
            for shadow in shadows.iter().filter(|s| !s.is_inset) {
                self.box_shadow_gpu(r, &shadow);
            }
            let uniform = r.is_uniform();
            let mut path: Option<BezPath> = None;
            if let Some(brush) = brush {
                if uniform {
                    if let Some(solid) = brush.as_solid_color_brush() {
                        if self.prepare() {
                            let rect = [
                                r.rect.x,
                                r.rect.y,
                                r.rect.width,
                                r.rect.height,
                                r.radii_top_left.x,
                                r.radii_top_left.y,
                            ];
                            let [red, green, blue, alpha] = color(solid.color(), brush.opacity());
                            self.bitmap.context(|c| unsafe {
                                ffi::qm_rectangle(c, rect.as_ptr(), red, green, blue, alpha)
                            });
                        }
                    } else {
                        let p = path.get_or_insert_with(|| rounded(r));
                        self.shape(Some(brush), None, p, Some(p), FillRule::NonZero);
                    }
                } else {
                    let p = path.get_or_insert_with(|| rounded(r));
                    self.shape(Some(brush), None, p, Some(p), FillRule::NonZero);
                }
            }
            for shadow in shadows.iter().filter(|s| s.is_inset) {
                self.box_shadow_gpu(r, &shadow);
            }
            if let Some(pen) = pen {
                let thickness = pen.thickness();
                let analytic_stroke = uniform
                    && thickness.is_finite()
                    && thickness > 0.
                    && pen.dash_style().is_none()
                    && (r.is_rounded()
                        || (pen.line_join() == PenLineJoin::Miter && pen.miter_limit() >= 1.414214));
                let drawn_analytic = if analytic_stroke {
                    if let Some(pen_brush) = pen.brush() {
                        if let Some(solid) = pen_brush.as_solid_color_brush() {
                            if self.prepare() {
                                let rect = [
                                    r.rect.x,
                                    r.rect.y,
                                    r.rect.width,
                                    r.rect.height,
                                    r.radii_top_left.x,
                                    r.radii_top_left.y,
                                ];
                                let [red, green, blue, alpha] =
                                    color(solid.color(), pen_brush.opacity());
                                self.bitmap.context(|c| unsafe {
                                    ffi::qm_rectangle_stroke(
                                        c,
                                        rect.as_ptr(),
                                        thickness,
                                        red,
                                        green,
                                        blue,
                                        alpha,
                                    )
                                });
                            }
                            true
                        } else {
                            false
                        }
                    } else {
                        true
                    }
                } else {
                    false
                };
                if !drawn_analytic {
                    let p = path.get_or_insert_with(|| rounded(r));
                    self.shape(None, Some(pen), p, Some(p), FillRule::NonZero);
                }
            }
            return;
        }
        #[cfg(not(feature = "metal"))]
        {
            if !r.is_rounded() && shadows.iter().next().is_none() {
                let mut fill_done = brush.is_none();
                if let Some(b) = brush {
                    if let Some(solid) = b.as_solid_color_brush() {
                        if self.prepare() {
                            let [red, green, blue, alpha] = color(solid.color(), b.opacity());
                            self.bitmap.context(|c| unsafe {
                                ffi::q_fill_rect(
                                    c,
                                    r.rect.x,
                                    r.rect.y,
                                    r.rect.width,
                                    r.rect.height,
                                    red,
                                    green,
                                    blue,
                                    alpha,
                                )
                            });
                        }
                        fill_done = true;
                    }
                }
                let mut pen_done = pen.is_none();
                if let Some(p) = pen {
                    let thickness = p.thickness();
                    if thickness.is_finite()
                        && thickness > 0.
                        && p.dash_style().is_none()
                        && p.line_join() == PenLineJoin::Miter
                    {
                        if let Some(pen_brush) = p.brush() {
                            if let Some(solid) = pen_brush.as_solid_color_brush() {
                                if self.prepare() {
                                    let [red, green, blue, alpha] =
                                        color(solid.color(), pen_brush.opacity());
                                    self.bitmap.context(|c| unsafe {
                                        ffi::q_stroke_rect(
                                            c,
                                            r.rect.x,
                                            r.rect.y,
                                            r.rect.width,
                                            r.rect.height,
                                            thickness,
                                            p.miter_limit(),
                                            red,
                                            green,
                                            blue,
                                            alpha,
                                        )
                                    });
                                }
                                pen_done = true;
                            }
                        } else {
                            pen_done = true;
                        }
                    }
                }
                if fill_done && pen_done {
                    return;
                }
                let path = rounded(r);
                self.shape(
                    if fill_done { None } else { brush },
                    if pen_done { None } else { pen },
                    &path,
                    if fill_done { None } else { Some(&path) },
                    FillRule::NonZero,
                );
                return;
            }
            let path = rounded(r);
            for shadow in shadows.iter() {
                if shadow.is_inset {
                    unsupported("inset shadow");
                    continue;
                }
                if !self.prepare() {
                    return;
                }
                let [red, g, b, a] = color(shadow.color, 1.);
                self.bitmap.context(|c| unsafe {
                    ffi::q_save(c);
                    ffi::q_shadow(
                        c,
                        shadow.offset_x,
                        shadow.offset_y,
                        shadow.blur,
                        red,
                        g,
                        b,
                        a,
                    )
                });
                let shadow_brush = immutable::ImmutableSolidColorBrush::new(shadow.color);
                self.fill(&path, FillRule::NonZero, &shadow_brush, r.rect);
                self.bitmap.context(|c| unsafe { ffi::q_restore(c) });
            }
            self.shape(brush, pen, &path, Some(&path), FillRule::NonZero)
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
        #[cfg(feature = "metal")]
        if r.width > 0. && r.height > 0. {
            let mut fill_done = brush.is_none();
            if let Some(solid) = brush.and_then(|b| b.as_solid_color_brush()) {
                if self.prepare() {
                    let rect = [r.x, r.y, r.width, r.height, r.width * 0.5, r.height * 0.5];
                    let [red, green, blue, alpha] = color(solid.color(), brush.unwrap().opacity());
                    self.bitmap.context(|c| unsafe {
                        ffi::qm_rectangle(c, rect.as_ptr(), red, green, blue, alpha)
                    });
                }
                fill_done = true;
            }
            let mut pen_done = pen.is_none();
            if let Some(pen) = pen {
                let thickness = pen.thickness();
                if thickness.is_finite() && thickness > 0. && pen.dash_style().is_none() {
                    if let Some(pen_brush) = pen.brush() {
                        if let Some(solid) = pen_brush.as_solid_color_brush() {
                            if self.prepare() {
                                let rect =
                                    [r.x, r.y, r.width, r.height, r.width * 0.5, r.height * 0.5];
                                let [red, green, blue, alpha] =
                                    color(solid.color(), pen_brush.opacity());
                                self.bitmap.context(|c| unsafe {
                                    ffi::qm_rectangle_stroke(
                                        c,
                                        rect.as_ptr(),
                                        thickness,
                                        red,
                                        green,
                                        blue,
                                        alpha,
                                    )
                                });
                            }
                            pen_done = true;
                        }
                    } else {
                        pen_done = true;
                    }
                }
            }
            if fill_done && pen_done {
                return;
            }
            let g = Geometry::ellipse(r);
            self.draw_geometry(
                if fill_done { None } else { brush },
                if pen_done { None } else { pen },
                &*g,
            );
            return;
        }
        let g = Geometry::ellipse(r);
        self.draw_geometry(brush, pen, &*g)
    }
    fn draw_glyph_run(&mut self, brush: Option<&dyn IBrush>, run: &dyn IGlyphRunImpl) {
        let (Some(brush), Some(run)) = (brush, run.as_any().downcast_ref::<GlyphRun>()) else {
            return;
        };
        if let Some(solid) = brush.as_solid_color_brush().filter(|_| run.simulations.is_empty()) {
            let [r, g, b, a] = color(solid.color(), brush.opacity());
            if !self.prepare() {
                return;
            }
            #[cfg(feature = "metal")]
            let text = self.text_options.last().copied().unwrap_or_default();
            #[cfg(feature = "metal")]
            let mut snapped = std::borrow::Cow::Borrowed(&run.positions[..]);
            #[cfg(feature = "metal")]
            if self.snaps_baseline(text) {
                let baseline = (run.origin.y * self.transform.m22 + self.transform.m32) * self.scale.y;
                let shift = (baseline.round() - baseline) / (self.transform.m22 * self.scale.y);
                if shift != 0. {
                    for position in snapped.to_mut().chunks_exact_mut(2) {
                        position[1] += shift;
                    }
                }
            }
            self.bitmap.context(|c| unsafe {
                #[cfg(feature = "metal")]
                {
                    let options = self.options.last().copied().unwrap_or_default();
                    let mode = if text.text_rendering_mode == TextRenderingMode::Unspecified {
                        options.text_rendering_mode
                    } else {
                        text.text_rendering_mode
                    };
                    ffi::qm_glyphs_options(
                        c,
                        run.font.raw(),
                        run.size,
                        run.ids.as_ptr(),
                        snapped.as_ptr(),
                        run.ids.len(),
                        r,
                        g,
                        b,
                        a,
                        native_hinting(text.text_hinting_mode),
                        (mode == TextRenderingMode::Alias || options.edge_mode == EdgeMode::Aliased)
                            as i32,
                        options.bitmap_interpolation_mode as i32,
                    );
                }
                #[cfg(not(feature = "metal"))]
                ffi::q_glyphs(
                    c,
                    run.font.raw(),
                    run.size,
                    run.ids.as_ptr(),
                    run.positions.as_ptr(),
                    run.ids.len(),
                    r,
                    g,
                    b,
                    a,
                );
            })
        } else {
            #[cfg(feature = "metal")]
            {
                let text = self.text_options.last().copied().unwrap_or_default();
                let options = self.options.last().copied().unwrap_or_default();
                let mode = if text.text_rendering_mode == TextRenderingMode::Unspecified {
                    options.text_rendering_mode
                } else {
                    text.text_rendering_mode
                };
                let shift = if self.snaps_baseline(text) && self.transform.m22 != 0. {
                    let baseline = (run.origin.y * self.transform.m22 + self.transform.m32) * self.scale.y;
                    (baseline.round() - baseline) / (self.transform.m22 * self.scale.y)
                } else {
                    0.
                };
                self.options.push(RenderOptions {
                    edge_mode: if mode == TextRenderingMode::Alias
                        || options.edge_mode == EdgeMode::Aliased
                    {
                        EdgeMode::Aliased
                    } else {
                        EdgeMode::Antialias
                    },
                    ..options
                });
                let path = kurbo::Affine::translate((0., shift)) * run.outlines();
                self.fill(
                    &path,
                    FillRule::NonZero,
                    brush,
                    run.bounds.translate(Vector::new(0., shift)),
                );
                self.draw_color_glyphs(brush, run, shift);
                self.options.pop();
            }
            #[cfg(not(feature = "metal"))]
            if run.simulations.is_empty() {
                if !run.ids.is_empty() && self.prepare() {
                    self.bitmap.context(|c| unsafe {
                        ffi::q_save(c);
                        ffi::q_clip_glyphs(
                            c,
                            run.font.raw(),
                            run.size,
                            run.ids.as_ptr(),
                            run.positions.as_ptr(),
                            run.ids.len(),
                        );
                    });
                    self.paint_clipped_brush(brush, run.bounds);
                    self.bitmap.context(|c| unsafe { ffi::q_restore(c) });
                }
            } else {
                self.fill(run.outlines(), FillRule::NonZero, brush, run.bounds);
            }
        }
    }
    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        Rc::new(Bitmap::new(size, Vector::new(96., 96.)))
    }
    fn push_clip(&mut self, r: Rect) {
        if !self.push_analytic_clip(r, Vector::new(0.0, 0.0)) {
            self.push_geometry_clip(&*Geometry::rectangle(r))
        }
    }
    fn push_clip_rounded(&mut self, r: RoundedRect) {
        let uniform = r.radii_top_left == r.radii_top_right
            && r.radii_top_left == r.radii_bottom_left
            && r.radii_top_left == r.radii_bottom_right;
        if !(uniform && self.push_analytic_clip(r.rect, r.radii_top_left)) {
            self.push_geometry_clip(&*Geometry::new(rounded(r), FillRule::NonZero))
        }
    }
    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion) {
        // A region of one rectangle (the dirty area of a frame that changed everywhere) is an
        // analytic clip: the clips inside it stay analytic too (section 9.19).
        if let [r] = region.rects()[..] {
            let rect = Rect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64);
            if self.push_analytic_clip(rect, Vector::new(0.0, 0.0)) {
                return;
            }
        }
        let mut path = BezPath::new();
        for r in region.rects() {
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
        self.bitmap.context(|c| unsafe { ffi::q_restore(c) });
        #[cfg(not(feature = "metal"))]
        {
            self.state_depth = self.state_depth.saturating_sub(1);
        }
        #[cfg(feature = "metal")]
        self.invalidate_prepared();
    }
    fn push_layer(&mut self, bounds: Rect) {
        #[cfg(feature = "metal")]
        self.begin_layer(1., 0, Some(bounds));
        #[cfg(not(feature = "metal"))]
        self.begin_layer_cpu(1., 0, Some(bounds));
    }
    fn pop_layer(&mut self) {
        self.bitmap.context(|c| unsafe { ffi::q_end_layer(c) });
        #[cfg(not(feature = "metal"))]
        {
            self.state_depth = self.state_depth.saturating_sub(1);
        }
        #[cfg(feature = "metal")]
        self.invalidate_prepared();
    }
    fn try_push_compositing_layer(
        &mut self,
        b: BitmapBlendingMode,
        opacity: f64,
        bounds: Rect,
    ) -> bool {
        if let Some(mode) = blend(b) {
            #[cfg(feature = "metal")]
            self.begin_layer(opacity, mode, Some(bounds));
            #[cfg(not(feature = "metal"))]
            self.begin_layer_cpu(opacity, mode, Some(bounds));
            true
        } else {
            false
        }
    }
    fn pop_compositing_layer(&mut self) {
        self.pop_layer()
    }
    fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) {
        #[cfg(feature = "metal")]
        self.begin_layer(opacity, 0, bounds);
        #[cfg(not(feature = "metal"))]
        self.begin_layer_cpu(opacity, 0, bounds);
    }
    fn pop_opacity(&mut self) {
        self.pop_layer()
    }
    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) {
        self.push_layer(bounds);
        self.masks
            .push((SharedBrush::from_brush(mask), bounds, self.transform));
    }
    fn pop_opacity_mask(&mut self) {
        if let Some((brush, bounds, m)) = self.masks.pop() {
            let old = self.transform;
            self.transform = m;
            #[cfg(not(feature = "metal"))]
            {
                self.state_depth += 1;
            }
            self.bitmap
                .context(|c| unsafe { ffi::q_begin_layer(c, 1., 22) });
            #[cfg(feature = "metal")]
            self.invalidate_prepared();
            if let Some(brush) = brush {
                self.fill(
                    &Geometry::rectangle(bounds).stroke,
                    FillRule::NonZero,
                    &brush,
                    bounds,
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
        let g = g
            .as_any()
            .downcast_ref::<Geometry>()
            .expect("Quartz geometry clip requires Quartz geometry");
        let Some(fill) = &g.fill else {
            // No fill means no additional clip, regardless of the transform.
            #[cfg(not(feature = "metal"))]
            {
                self.state_depth += 1;
            }
            self.bitmap.context(|c| unsafe { ffi::q_save(c) });
            return;
        };
        if !self.prepare() {
            #[cfg(not(feature = "metal"))]
            {
                self.state_depth += 1;
            }
            let empty = geometry::native(&BezPath::new());
            self.bitmap.context(|c| unsafe {
                ffi::q_save(c);
                ffi::q_clip(c, empty.0, 0);
            });
            return;
        }
        #[cfg(not(feature = "metal"))]
        {
            self.state_depth += 1;
        }
        self.bitmap.context(|c| unsafe { ffi::q_save(c) });
        let path = geometry::native(fill);
        self.bitmap
            .context(|c| unsafe { ffi::q_clip(c, path.0, i32::from(g.rule == FillRule::EvenOdd)) })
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
        cfg!(feature = "metal")
    }
    fn draw_primitive_batches(&mut self, batches: &[ferroui_rendering_contracts::rendering::UiPrimitiveBatch<'_>]) {
        #[cfg(not(feature = "metal"))]
        {
            ferroui_rendering_contracts::rendering::replay_primitive_batches_default(self, batches);
        }
        #[cfg(feature = "metal")]
        {
            use ferroui_rendering_contracts::rendering::{
                rgba_f32_to_color, UiPrimitiveBatch, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
            };
            if batches.is_empty() {
                return;
            }
            let saved_transform = self.transform();
            let mut current_transform = saved_transform;
            for batch in batches {
                match batch {
                    UiPrimitiveBatch::Quads(quads) => {
                        for quad in *quads {
                            let w = quad.bounds[2] as f64;
                            let h = quad.bounds[3] as f64;
                            if w <= 0.0 || h <= 0.0 {
                                continue;
                            }
                            let m = quad.matrix();
                            if m != current_transform {
                                self.set_transform(m);
                                current_transform = m;
                            }
                            let clip = quad.local_clip();
                            if let Some(clip_rect) = clip {
                                self.push_clip(clip_rect);
                            }
                            let c = quad.corner_radii;
                            let is_rounded = (quad.flags & UI_QUAD_IS_ROUNDED) != 0;
                            let uniform = !is_rounded || (c[0] == c[1] && c[1] == c[2] && c[2] == c[3]);
                            if uniform && self.prepare() {
                                let radius = if is_rounded { c[0] as f64 } else { 0.0 };
                                let rect = [quad.bounds[0] as f64, quad.bounds[1] as f64, w, h, radius, radius];
                                if (quad.flags & UI_QUAD_HAS_FILL) != 0 {
                                    let [red, green, blue, alpha] =
                                        color(rgba_f32_to_color(quad.fill_rgba), quad.opacity as f64);
                                    self.bitmap.context(|ctx| unsafe {
                                        ffi::qm_rectangle(ctx, rect.as_ptr(), red, green, blue, alpha)
                                    });
                                }
                                if (quad.flags & UI_QUAD_HAS_BORDER) != 0 && quad.border_width > 0.0 {
                                    let [red, green, blue, alpha] =
                                        color(rgba_f32_to_color(quad.border_rgba), quad.opacity as f64);
                                    self.bitmap.context(|ctx| unsafe {
                                        ffi::qm_rectangle_stroke(
                                            ctx,
                                            rect.as_ptr(),
                                            quad.border_width as f64,
                                            red,
                                            green,
                                            blue,
                                            alpha,
                                        )
                                    });
                                }
                            } else {
                                let single = [*quad];
                                ferroui_rendering_contracts::rendering::replay_primitive_batches_default(
                                    self,
                                    &[UiPrimitiveBatch::Quads(&single)],
                                );
                            }
                            if clip.is_some() {
                                self.pop_clip();
                            }
                        }
                    }
                    other => {
                        let single = match other {
                            UiPrimitiveBatch::Shadows(s) => UiPrimitiveBatch::Shadows(s),
                            UiPrimitiveBatch::GlyphRuns { font_key, items } => {
                                UiPrimitiveBatch::GlyphRuns { font_key: *font_key, items }
                            }
                            UiPrimitiveBatch::Sprites { texture_key, items } => {
                                UiPrimitiveBatch::Sprites { texture_key: *texture_key, items }
                            }
                            UiPrimitiveBatch::Quads(_) => unreachable!(),
                        };
                        if current_transform != saved_transform {
                            self.set_transform(saved_transform);
                        }
                        ferroui_rendering_contracts::rendering::replay_primitive_batches_default(self, &[single]);
                        current_transform = self.transform();
                    }
                }
            }
            if current_transform != saved_transform {
                self.set_transform(saved_transform);
            }
        }
    }
    #[cfg(feature = "metal")]
    fn as_drawing_context_impl_with_effects(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        Some(self)
    }
    #[cfg(feature = "metal")]
    fn as_drawing_context_impl_with_layer_effects(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> {
        Some(self)
    }
    #[cfg(feature = "metal")]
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
            self.bitmap.context(|c| unsafe { ffi::q_restore(c) });
            #[cfg(feature = "metal")]
            self.bitmap.context(|c| unsafe { ffi::qm_end_context(c) });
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
        if blend(options.bitmap_blending_mode).is_none() {
            return true;
        }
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
        crate::scene3d::draw_scene_3d(&self.bitmap, device, bounds, antialiased, &frame.scene)
    }
}

/// The hinting the renderer is given for `mode`: an unspecified mode is strong hinting, as the Skia
/// backend resolves it (`text_rendering_settings.rs`). The renderer draws hinted text from Core
/// Text glyph images in its atlas and unhinted text (`None`) as outlines; passing the unspecified
/// mode through drew every text that asked for nothing as outlines flattened on the processor.
#[cfg(feature = "metal")]
fn native_hinting(mode: ferroui_rendering_contracts::media::TextHintingMode) -> i32 {
    match mode {
        ferroui_rendering_contracts::media::TextHintingMode::Unspecified => ferroui_rendering_contracts::media::TextHintingMode::Strong as i32,
        mode => mode as i32,
    }
}
