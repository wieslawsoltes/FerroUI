//! Multi-backend renderer router (VelloCpu, VelloHybrid, VelloGpu, Skia, Direct2D, Quartz,
//! ProGPU, ProGPU.Rust, SoftwareHeadless) plus bitmap, geometry, text measurement, and glyph-run
//! resource factories.

use crate::abi::*;
use crate::store::set_last_error;
use ferroui_geometry::{PixelSize, Point, Size, Vector};
use ferroui_graphics_contracts::{AlphaFormat, PixelFormat};
use ferroui_render::{RenderBackendKind, Renderer};
use ferroui_rendering_contracts::media::immutable::ImmutablePen;
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, TextShaperOptions};
use ferroui_rendering_contracts::media::{
    FillRule, FontStretch, FontStyle, FontWeight, GeometryCombineMode, SweepDirection,
};
use ferroui_rendering_contracts::{IGeometryImpl, IGlyphRunImpl, SharedBitmapImpl};
use std::io::Cursor;
use std::sync::Arc;

pub struct HostRenderer {
    pub renderer: Renderer,
    pub active_backend: u32,
}

pub struct HostBitmap {
    pub bitmap: Arc<SharedBitmapImpl>,
}

pub struct HostGeometry {
    pub geometry: Arc<dyn IGeometryImpl>,
}

pub struct HostGlyphRun {
    pub glyph_run: Arc<dyn IGlyphRunImpl>,
}

impl HostRenderer {
    pub fn create(
        requested_backend: u32,
        cfg: Option<&FerroHostRendererConfig>,
    ) -> Result<Self, FerroHostStatus> {
        let _max_gpu_cache = cfg.map(|c| c.max_gpu_cache_bytes).unwrap_or(0);

        match requested_backend {
            FERRO_HOST_REN_AUTO => Self::create_auto(_max_gpu_cache),
            FERRO_HOST_REN_VELLO_CPU => Self::create_vello_cpu(),
            FERRO_HOST_REN_VELLO_HYBRID => Self::create_vello_hybrid(_max_gpu_cache),
            FERRO_HOST_REN_VELLO_GPU => Self::create_vello_gpu(_max_gpu_cache),
            FERRO_HOST_REN_SKIA => Self::create_skia(_max_gpu_cache),
            FERRO_HOST_REN_DIRECT2D => Self::create_direct2d(),
            FERRO_HOST_REN_QUARTZ => Self::create_quartz(),
            FERRO_HOST_REN_PROGPU => Self::create_progpu(),
            FERRO_HOST_REN_PROGPU_RUST => Self::create_progpu_rust(),
            FERRO_HOST_REN_SOFTWARE_HEADLESS => Self::create_software_headless(),
            _ => {
                set_last_error(format!("unknown render backend id: {requested_backend}"));
                Err(FERRO_HOST_ERR_INVALID_ARG)
            }
        }
    }

    fn create_auto(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-cpu")]
        {
            let _ = max_gpu_cache;
            return Self::create_vello_cpu();
        }
        #[cfg(all(not(feature = "vello-cpu"), feature = "skia"))]
        {
            return Self::create_skia(max_gpu_cache);
        }
        #[cfg(all(not(feature = "vello-cpu"), not(feature = "skia"), feature = "progpu-rust"))]
        {
            let _ = max_gpu_cache;
            return Self::create_progpu_rust();
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            not(feature = "progpu-rust"),
            feature = "progpu"
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_progpu();
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            feature = "quartz",
            any(target_os = "macos", target_os = "ios")
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_quartz();
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            feature = "direct2d",
            windows
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_direct2d();
        }
        #[allow(unreachable_code)]
        {
            let _ = max_gpu_cache;
            set_last_error("no rendering backend feature is enabled in ferroui-host-capi");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_cpu() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-cpu")]
        {
            Ok(Self {
                renderer: Renderer::vello_cpu(),
                active_backend: FERRO_HOST_REN_VELLO_CPU,
            })
        }
        #[cfg(not(feature = "vello-cpu"))]
        {
            set_last_error("VelloCpu backend requires feature `vello-cpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_hybrid(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-hybrid")]
        {
            let mut opts = ferroui_render::vello::VelloOptions::default();
            opts.rendering_modes = [
                Some(ferroui_render::vello::VelloRenderingMode::Hybrid),
                Some(ferroui_render::vello::VelloRenderingMode::Cpu),
                None,
            ];
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: Renderer::vello(opts),
                active_backend: FERRO_HOST_REN_VELLO_HYBRID,
            })
        }
        #[cfg(not(feature = "vello-hybrid"))]
        {
            let _ = max_gpu_cache;
            set_last_error("VelloHybrid backend requires feature `vello-hybrid`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_gpu(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-gpu")]
        {
            let mut opts = ferroui_render::vello::VelloOptions::default();
            opts.rendering_modes = [
                Some(ferroui_render::vello::VelloRenderingMode::Gpu),
                Some(ferroui_render::vello::VelloRenderingMode::Cpu),
                None,
            ];
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: Renderer::vello(opts),
                active_backend: FERRO_HOST_REN_VELLO_GPU,
            })
        }
        #[cfg(not(feature = "vello-gpu"))]
        {
            let _ = max_gpu_cache;
            set_last_error("VelloGpu backend requires feature `vello-gpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_skia(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "skia")]
        {
            let mut opts = ferroui_render::skia::SkiaOptions::default();
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: Renderer::skia(opts),
                active_backend: FERRO_HOST_REN_SKIA,
            })
        }
        #[cfg(not(feature = "skia"))]
        {
            let _ = max_gpu_cache;
            set_last_error("Skia backend requires feature `skia`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_direct2d() -> Result<Self, FerroHostStatus> {
        #[cfg(all(feature = "direct2d", windows))]
        {
            Ok(Self {
                renderer: Renderer::direct2d(),
                active_backend: FERRO_HOST_REN_DIRECT2D,
            })
        }
        #[cfg(not(all(feature = "direct2d", windows)))]
        {
            set_last_error("Direct2D backend requires Windows and feature `direct2d`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_quartz() -> Result<Self, FerroHostStatus> {
        #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
        {
            Ok(Self {
                renderer: Renderer::quartz(),
                active_backend: FERRO_HOST_REN_QUARTZ,
            })
        }
        #[cfg(not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))))]
        {
            set_last_error("Quartz backend requires macOS/iOS and feature `quartz`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_progpu() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "progpu")]
        {
            let (render_interface, font_manager, text_shaper) = ferroui_progpu::create_standalone();
            let renderer = Renderer::from_parts(
                RenderBackendKind::ProGpu,
                render_interface,
                font_manager,
                Some(text_shaper),
                None,
            );
            Ok(Self {
                renderer,
                active_backend: FERRO_HOST_REN_PROGPU,
            })
        }
        #[cfg(not(feature = "progpu"))]
        {
            set_last_error("ProGPU backend requires feature `progpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_progpu_rust() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "progpu-rust")]
        {
            let (render_interface, font_manager, text_shaper) =
                ferroui_progpu_rust::create_standalone();
            let renderer = Renderer::from_parts(
                RenderBackendKind::ProGpu,
                render_interface,
                font_manager,
                Some(text_shaper),
                None,
            );
            Ok(Self {
                renderer,
                active_backend: FERRO_HOST_REN_PROGPU_RUST,
            })
        }
        #[cfg(not(feature = "progpu-rust"))]
        {
            set_last_error("ProGPU.Rust backend requires feature `progpu-rust`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_software_headless() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-cpu")]
        {
            return Ok(Self {
                renderer: Renderer::vello_cpu(),
                active_backend: FERRO_HOST_REN_SOFTWARE_HEADLESS,
            });
        }
        #[cfg(all(not(feature = "vello-cpu"), feature = "skia"))]
        {
            return Ok(Self {
                renderer: Renderer::skia(ferroui_render::skia::SkiaOptions::default()),
                active_backend: FERRO_HOST_REN_SOFTWARE_HEADLESS,
            });
        }
        #[allow(unreachable_code)]
        {
            set_last_error("SoftwareHeadless backend requires `vello-cpu` or `skia` feature");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    /// Uploads tightly-packed or strided straight RGBA8 pixels into a backend `SharedBitmapImpl`.
    pub fn load_rgba_bitmap(
        &self,
        width: u32,
        height: u32,
        stride: u32,
        rgba: &[u8],
    ) -> Arc<SharedBitmapImpl> {
        let ri = self.renderer.render_interface();
        let size = PixelSize::new(width as i32, height as i32);
        let dpi = Vector::new(96.0, 96.0);
        if ri.is_supported_bitmap_pixel_format(PixelFormat::RGBA8888) {
            ri.load_bitmap_from_pixels(
                PixelFormat::RGBA8888,
                AlphaFormat::Unpremul,
                rgba,
                size,
                dpi,
                stride as i32,
            )
        } else {
            // Convert RGBA8 -> BGRA8 for backends that only accept BGRA8888.
            let tight_stride = (width as usize) * 4;
            let mut bgra = vec![0u8; tight_stride * (height as usize)];
            for row in 0..(height as usize) {
                let src_row = &rgba[row * (stride as usize)..row * (stride as usize) + tight_stride];
                let dst_row = &mut bgra[row * tight_stride..(row + 1) * tight_stride];
                for (src_px, dst_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = src_px[3];
                }
            }
            ri.load_bitmap_from_pixels(
                PixelFormat::BGRA8888,
                AlphaFormat::Unpremul,
                &bgra,
                size,
                dpi,
                tight_stride as i32,
            )
        }
    }

    pub fn create_bitmap_rgba(
        &self,
        width: u32,
        height: u32,
        stride: u32,
        rgba: &[u8],
    ) -> Result<HostBitmap, FerroHostStatus> {
        if width == 0 || height == 0 {
            set_last_error("bitmap width and height must be > 0");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let min_row = (width as usize).saturating_mul(4);
        let effective_stride = if stride == 0 { min_row } else { stride as usize };
        if effective_stride < min_row {
            set_last_error("bitmap stride smaller than width * 4");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let needed = effective_stride.saturating_mul(height as usize);
        if rgba.len() < needed {
            set_last_error("bitmap RGBA buffer smaller than stride * height");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let bitmap = self.load_rgba_bitmap(width, height, effective_stride as u32, rgba);
        Ok(HostBitmap { bitmap })
    }

    pub fn decode_bitmap(&self, encoded: &[u8]) -> Result<HostBitmap, FerroHostStatus> {
        if encoded.is_empty() {
            set_last_error("encoded bitmap buffer is empty");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let mut cursor = Cursor::new(encoded);
        let bitmap = self
            .renderer
            .render_interface()
            .load_bitmap(&mut cursor)
            .map_err(|err| {
                set_last_error(format!("bitmap decode failed: {err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            })?;
        Ok(HostBitmap { bitmap })
    }

    pub fn create_path_geometry(
        &self,
        verbs: &[u8],
        coords: &[f32],
        fill_rule: u32,
    ) -> Result<HostGeometry, FerroHostStatus> {
        let mut needed_coords = 0usize;
        for &verb in verbs {
            needed_coords += match verb {
                FERRO_HOST_VERB_MOVE_TO | FERRO_HOST_VERB_LINE_TO => 2,
                FERRO_HOST_VERB_QUAD_TO => 4,
                FERRO_HOST_VERB_CUBIC_TO => 6,
                FERRO_HOST_VERB_ARC_TO => 7,
                FERRO_HOST_VERB_CLOSE => 0,
                other => {
                    set_last_error(format!("invalid path verb: {other}"));
                    return Err(FERRO_HOST_ERR_INVALID_ARG);
                }
            };
        }
        if coords.len() < needed_coords {
            set_last_error(format!(
                "path coords buffer too short: need {needed_coords}, got {}",
                coords.len()
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        let rule = match fill_rule {
            FERRO_HOST_FILL_EVEN_ODD => FillRule::EvenOdd,
            FERRO_HOST_FILL_NON_ZERO => FillRule::NonZero,
            _ => {
                set_last_error(format!("invalid fill rule: {fill_rule}"));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        };

        let geometry = self.renderer.build_path(|pb| {
            pb.fill_rule(rule);
            let mut ci = 0usize;
            for &verb in verbs {
                match verb {
                    FERRO_HOST_VERB_MOVE_TO => {
                        pb.move_to(Point::new(coords[ci] as f64, coords[ci + 1] as f64));
                        ci += 2;
                    }
                    FERRO_HOST_VERB_LINE_TO => {
                        pb.line_to(Point::new(coords[ci] as f64, coords[ci + 1] as f64));
                        ci += 2;
                    }
                    FERRO_HOST_VERB_QUAD_TO => {
                        pb.quadratic_to(
                            Point::new(coords[ci] as f64, coords[ci + 1] as f64),
                            Point::new(coords[ci + 2] as f64, coords[ci + 3] as f64),
                        );
                        ci += 4;
                    }
                    FERRO_HOST_VERB_CUBIC_TO => {
                        pb.cubic_to(
                            Point::new(coords[ci] as f64, coords[ci + 1] as f64),
                            Point::new(coords[ci + 2] as f64, coords[ci + 3] as f64),
                            Point::new(coords[ci + 4] as f64, coords[ci + 5] as f64),
                        );
                        ci += 6;
                    }
                    FERRO_HOST_VERB_ARC_TO => {
                        let end = Point::new(coords[ci] as f64, coords[ci + 1] as f64);
                        let radii = Size::new(coords[ci + 2] as f64, coords[ci + 3] as f64);
                        let rot = coords[ci + 4] as f64;
                        let large = coords[ci + 5] != 0.0;
                        let sweep = if coords[ci + 6] != 0.0 {
                            SweepDirection::Clockwise
                        } else {
                            SweepDirection::CounterClockwise
                        };
                        pb.arc_to(end, radii, rot, large, sweep);
                        ci += 7;
                    }
                    FERRO_HOST_VERB_CLOSE => {
                        pb.close();
                    }
                    _ => unreachable!(),
                }
            }
        });
        Ok(HostGeometry { geometry })
    }

    pub fn combine_geometries(
        &self,
        a: &HostGeometry,
        b: &HostGeometry,
        combine_mode: u32,
    ) -> Result<HostGeometry, FerroHostStatus> {
        let mode = match combine_mode {
            FERRO_HOST_COMBINE_UNION => GeometryCombineMode::Union,
            FERRO_HOST_COMBINE_INTERSECT => GeometryCombineMode::Intersect,
            FERRO_HOST_COMBINE_XOR => GeometryCombineMode::Xor,
            FERRO_HOST_COMBINE_EXCLUDE => GeometryCombineMode::Exclude,
            _ => {
                set_last_error(format!("invalid geometry combine mode: {combine_mode}"));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        };
        let combined = self.renderer.render_interface().create_combined_geometry(
            mode,
            Arc::clone(&a.geometry),
            Arc::clone(&b.geometry),
        );
        Ok(HostGeometry { geometry: combined })
    }

    /// Shapes `text` into a backend `IGlyphRunImpl`. Uses the active text shaper (HarfBuzz,
    /// CoreText, DirectWrite, ProGPU) when available, and falls back to direct `GlyphTypeface`
    /// cmap + horizontal advance metrics when no shaper is compiled in.
    pub fn create_glyph_run_utf8(
        &self,
        family: Option<&str>,
        font_size: f32,
        weight: u32,
        slant: u32,
        text: &str,
        baseline_origin: Point,
    ) -> Result<Arc<dyn IGlyphRunImpl>, FerroHostStatus> {
        let em = if font_size > 0.0 { font_size as f64 } else { 14.0 };
        let style = map_font_style(slant);
        let fw = map_font_weight(weight);
        let typeface = self
            .renderer
            .resolve_typeface(family, style, fw, FontStretch::Normal)
            .map_err(|err| {
                set_last_error(format!("font resolution failed: {err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            })?;

        if let Ok(run) = self.renderer.shape_glyph_run(text, &typeface, em, baseline_origin, 0.0) {
            return Ok(run);
        }

        // Shaper-free cmap fallback so text renders even with default features (no HarfBuzz).
        let design_em = typeface.metrics().design_em_height.max(1) as f64;
        let scale = em / design_em;
        let cmap = typeface.character_to_glyph_map();
        let mut glyphs = Vec::with_capacity(text.len());
        let mut utf16_idx = 0i32;
        for ch in text.chars() {
            let gid = cmap.try_get_glyph(ch as i32).unwrap_or(0);
            let adv_units = typeface
                .try_get_horizontal_glyph_advance(gid)
                .unwrap_or((design_em * 0.55) as u16) as f64;
            glyphs.push(GlyphInfo::new(gid, utf16_idx, adv_units * scale));
            utf16_idx += ch.len_utf16() as i32;
        }
        Ok(self
            .renderer
            .render_interface()
            .create_glyph_run(&typeface, em, &glyphs, baseline_origin))
    }

    /// Measures UTF-8 text using the resolved typeface & shaper, with deterministic font-free
    /// metric fallback when running in minimal headless environments without installed system fonts.
    pub fn measure_text_utf8(
        &self,
        family: Option<&str>,
        font_size: f32,
        weight: u32,
        slant: u32,
        text: &str,
        max_width: f32,
    ) -> FerroHostTextMetrics {
        let em = if font_size > 0.0 { font_size as f64 } else { 14.0 };
        let style = map_font_style(slant);
        let fw = map_font_weight(weight);

        let resolved = self
            .renderer
            .resolve_typeface(family, style, fw, FontStretch::Normal)
            .ok();

        let (ascent, descent, line_height) = if let Some(ref tf) = resolved {
            let m = tf.metrics();
            let design_em = m.design_em_height.max(1) as f64;
            let scale = em / design_em;
            let asc = (-m.ascent as f64).abs() * scale;
            let desc = (m.descent as f64).abs() * scale;
            let lh = (m.line_spacing().max(m.design_em_height as i32) as f64) * scale;
            (asc, desc, lh.max(em))
        } else {
            (em * 0.8, em * 0.2, em * 1.2)
        };

        if text.is_empty() {
            return FerroHostTextMetrics {
                width: 0.0,
                height: line_height as f32,
                ascent: ascent as f32,
                descent: descent as f32,
                line_height: line_height as f32,
                line_count: 1,
            };
        }

        let measure_line = |line: &str| -> f64 {
            if line.is_empty() {
                return 0.0;
            }
            if let Some(ref tf) = resolved {
                if let Some(shaper) = self.renderer.text_shaper() {
                    let _ = tf.text_shaper_typeface_with(&**shaper);
                    let utf16: Vec<u16> = line.encode_utf16().collect();
                    let memory = ferroui_platform_core::utilities::ReadOnlyMemory::new(utf16.into());
                    let options = TextShaperOptions::with_all(
                        tf.clone(),
                        em,
                        0,
                        None,
                        0.0,
                        0.0,
                        None,
                    );
                    let shaped = shaper.shape_text(&memory, &options);
                    return shaped
                        .glyph_infos()
                        .iter()
                        .map(|g| g.glyph_advance)
                        .sum::<f64>()
                        .max(0.0);
                }
                let design_em = tf.metrics().design_em_height.max(1) as f64;
                let scale = em / design_em;
                let cmap = tf.character_to_glyph_map();
                return line
                    .chars()
                    .map(|ch| {
                        let gid = cmap.try_get_glyph(ch as i32).unwrap_or(0);
                        let adv = tf
                            .try_get_horizontal_glyph_advance(gid)
                            .unwrap_or((design_em * 0.55) as u16) as f64;
                        adv * scale
                    })
                    .sum();
            }
            // Deterministic fallback when no system font is installed.
            line.chars()
                .map(|ch| if ch.is_whitespace() { em * 0.35 } else { em * 0.6 })
                .sum()
        };

        let wrap_limit = if max_width > 0.0 { Some(max_width as f64) } else { None };
        let mut max_line_w = 0.0f64;
        let mut line_count = 0u32;

        for raw_line in text.split('\n') {
            let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let w = measure_line(raw_line);
            if let Some(limit) = wrap_limit {
                if w > limit && limit > 0.0 {
                    let wrapped = (w / limit).ceil().max(1.0) as u32;
                    line_count = line_count.saturating_add(wrapped);
                    max_line_w = max_line_w.max(limit);
                    continue;
                }
            }
            line_count = line_count.saturating_add(1);
            max_line_w = max_line_w.max(w);
        }
        line_count = line_count.max(1);

        FerroHostTextMetrics {
            width: max_line_w as f32,
            height: (line_count as f64 * line_height) as f32,
            ascent: ascent as f32,
            descent: descent as f32,
            line_height: line_height as f32,
            line_count,
        }
    }
}

impl HostGeometry {
    pub fn hit_test(&self, x: f32, y: f32, stroke_width: f32) -> bool {
        let pt = Point::new(x as f64, y as f64);
        if stroke_width > 0.0 {
            let pen = ImmutablePen::from_uint32(0xFFFF_FFFF, stroke_width as f64);
            self.geometry.stroke_contains(Some(&pen), pt)
        } else {
            self.geometry.fill_contains(pt)
        }
    }

    pub fn bounds(&self) -> FerroHostRectF {
        let b = self.geometry.bounds();
        FerroHostRectF {
            x: b.x as f32,
            y: b.y as f32,
            width: b.width as f32,
            height: b.height as f32,
        }
    }
}

pub fn map_font_weight(weight: u32) -> FontWeight {
    if weight == 0 {
        FontWeight::Normal
    } else {
        FontWeight(weight.clamp(1, 1000) as i32)
    }
}

pub fn map_font_style(slant: u32) -> FontStyle {
    match slant {
        1 => FontStyle::Italic,
        2 => FontStyle::Oblique,
        _ => FontStyle::Normal,
    }
}

#[allow(unused_imports)]
use RenderBackendKind as _;
