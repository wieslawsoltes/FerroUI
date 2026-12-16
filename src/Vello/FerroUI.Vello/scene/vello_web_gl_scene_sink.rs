use crate::scene::vello_cpu_scene_sink::{
    axis_aligned_rect, closed_form_std_dev, stroke_outline, with_prepared, ALIASING_THRESHOLD,
};
use crate::scene::{
    IVelloSceneSink, VelloSceneBrush, VelloSceneCapabilities, VelloSceneGlyphRun, VelloScenePaint, VelloScenePixelRect,
};
use crate::vello_options::VelloRenderingMode;
use crate::web_gl::{log_render_failure, VelloWebGlGpu, VelloWebGlTexture, WebGlImagePlacement};
use glifo::{FontEmbolden, Glyph};
use kurbo::{Affine, BezPath, Diagonal2, Rect, Shape, Stroke};
use peniko::{BlendMode, Fill, ImageBrush, ImageSampler};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use vello_gpu::{ImageSource, PaintType, RectU16, Scene, TextureId};

pub(crate) type RetainedWebGlFrameSlot = Rc<RefCell<Option<(Rc<VelloWebGlTexture>, u16, u16)>>>;

/// The scene of the hybrid mode in a web page: the scene of `vello_gpu`,
/// drawn by its WebGL2 renderer into the drawing buffer of a canvas.
///
/// The scene is the one [`VelloHybridSceneSink`](crate::scene) records for
/// the renderer over `wgpu`, and it is recorded the same way (see there for
/// the three things the renderer does not do itself: destructive
/// compositions of a shape, images as pixels, mask layers). What differs is
/// where it ends: this sink belongs to the canvas of one WebGL2 context
/// ([`VelloWebGlGpu`]) and is rendered there and nowhere else
/// ([`render_to_canvas`](IVelloSceneSink::render_to_canvas)). A scene that
/// ends in memory is drawn by the CPU mode.
pub struct VelloWebGlSceneSink {
    gpu: Rc<VelloWebGlGpu>,
    scene: Scene,
    /// GPU-resident WebGL2 images pinned by this scene (no CPU pixel clones held).
    images: HashMap<u64, WebGlImagePlacement>,
    /// The textures of the context the scene paints with: held until the scene is rendered, so
    /// the pool does not hand them out again before.
    textures: Vec<Rc<VelloWebGlTexture>>,
    /// Shared slot holding the previous presented canvas snapshot on the GPU
    /// (for primary canvas targets only; `None` for offscreen effect scenes).
    retained_frame: Option<RetainedWebGlFrameSlot>,
    /// Dirty rectangles cleared on top of the retained frame during this frame.
    retained_cleared: Option<Vec<VelloScenePixelRect>>,
    open_clips: usize,
    retained_clip_depth: usize,
    exited_retained_clip: bool,
    unbounded_after_retain: bool,
    drew_any: bool,
}

impl Drop for VelloWebGlSceneSink {
    fn drop(&mut self) {
        self.unpin_images();
    }
}

impl VelloWebGlSceneSink {
    fn unpin_images(&mut self) {
        if self.images.is_empty() {
            return;
        }
        let ids: Vec<u64> = self.images.drain().map(|(id, _)| id).collect();
        self.gpu.unpin_images(ids);
    }

    /// Creates the scene of a frame of the canvas of `gpu`, of the size the
    /// drawing buffer of the canvas has for that frame.
    pub fn new(gpu: Rc<VelloWebGlGpu>, width: u16, height: u16) -> Self {
        Self {
            gpu,
            scene: Scene::new(width, height),
            images: HashMap::new(),
            textures: Vec::new(),
            retained_frame: None,
            retained_cleared: None,
            open_clips: 0,
            retained_clip_depth: 0,
            exited_retained_clip: false,
            unbounded_after_retain: false,
            drew_any: false,
        }
    }

    /// Creates a primary canvas scene backed by `retained_frame` for GPU-only
    /// dirty-rect partial redraws.
    pub(crate) fn with_retained_frame(
        gpu: Rc<VelloWebGlGpu>,
        width: u16,
        height: u16,
        retained_frame: RetainedWebGlFrameSlot,
    ) -> Self {
        let mut sink = Self::new(gpu, width, height);
        sink.retained_frame = Some(retained_frame);
        sink
    }

    fn matching_retained_texture(&self) -> Option<Rc<VelloWebGlTexture>> {
        let slot = self.retained_frame.as_ref()?;
        let guard = slot.borrow();
        let (tex, w, h) = guard.as_ref()?;
        (*w == self.scene.width() && *h == self.scene.height()).then(|| tex.clone())
    }

    #[inline]
    fn note_draw(&mut self) {
        self.drew_any = true;
        if self.retained_cleared.is_some()
            && (self.exited_retained_clip || self.open_clips < self.retained_clip_depth)
        {
            self.unbounded_after_retain = true;
        }
    }

    fn set_anti_alias(&mut self, anti_alias: bool) {
        self.scene.set_aliasing_threshold(if anti_alias { None } else { Some(ALIASING_THRESHOLD) });
    }

    /// The paint in the form of the renderer, and its transform from the
    /// space of the paint to the pixels of the target.
    fn paint(&mut self, paint: &VelloScenePaint, transform: Affine) -> (PaintType, Affine) {
        let paint_type = match &paint.brush {
            VelloSceneBrush::Solid(color) => PaintType::Solid(*color),
            VelloSceneBrush::Gradient(gradient) => PaintType::Gradient(gradient.clone()),
            VelloSceneBrush::Image(image) => {
                let id = image.image.data.id();
                let max_dim = self.gpu.max_texture_size();
                let placement = if let Some(&cached) = self.images.get(&id) {
                    cached
                } else if let Some(p) = self.gpu.ensure_image_uploaded_and_pin(&image.image) {
                    self.images.insert(id, p);
                    p
                } else {
                    WebGlImagePlacement { texture_id: id, x0: 0, y0: 0 }
                };
                let pad_w = crate::web_gl::hybrid_pad_extent(
                    image.image.width,
                    max_dim,
                    image.x_extend,
                    image.quality,
                );
                let pad_h = crate::web_gl::hybrid_pad_extent(
                    image.image.height,
                    max_dim,
                    image.y_extend,
                    image.quality,
                );

                PaintType::Image(ImageBrush {
                    image: ImageSource::ExternalTexture {
                        id: TextureId(placement.texture_id),
                        source_region: RectU16 {
                            x0: placement.x0,
                            y0: placement.y0,
                            x1: placement.x0.saturating_add(pad_w),
                            y1: placement.y0.saturating_add(pad_h),
                        },
                        may_have_transparency: true,
                    },
                    sampler: ImageSampler {
                        x_extend: image.x_extend,
                        y_extend: image.y_extend,
                        quality: image.quality,
                        alpha: image.alpha,
                    },
                })
            }
        };

        (paint_type, transform * paint.transform)
    }
}

/// Whether a font has glyphs that are pictures of fixed sizes.
fn has_bitmap_strikes(font: &peniko::FontData) -> bool {
    use skrifa::MetadataProvider;

    skrifa::FontRef::from_index(font.data.as_ref(), font.index).is_ok_and(|font| !font.bitmap_strikes().is_empty())
}

impl IVelloSceneSink for VelloWebGlSceneSink {
    fn rendering_mode(&self) -> VelloRenderingMode {
        VelloRenderingMode::Hybrid
    }

    fn capabilities(&self) -> VelloSceneCapabilities {
        // The drawing buffer of a canvas is not read back: what ends in
        // memory is drawn by the CPU mode.
        VelloSceneCapabilities {
            blend_layers: true,
            aliased_edges: true,
            aliased_rectangles: true,
            image_paints: true,
            read_back: false,
            device_textures: false,
            retained_targets: self.matching_retained_texture().is_some(),
        }
    }

    fn width(&self) -> u16 {
        self.scene.width()
    }

    fn height(&self) -> u16 {
        self.scene.height()
    }

    fn reset(&mut self) {
        self.scene.reset();
        self.unpin_images();
        self.textures.clear();
        self.retained_cleared = None;
        self.open_clips = 0;
        self.retained_clip_depth = 0;
        self.exited_retained_clip = false;
        self.unbounded_after_retain = false;
        self.drew_any = false;
    }

    fn retain_target(&mut self, cleared: &[VelloScenePixelRect]) {
        if let Some(existing) = &mut self.retained_cleared {
            existing.extend_from_slice(cleared);
            self.retained_clip_depth = self.open_clips;
        } else {
            self.retained_cleared = Some(cleared.to_vec());
            self.retained_clip_depth = self.open_clips;
        }
        self.exited_retained_clip = false;
    }

    fn draw_retained_backdrop(&mut self) -> bool {
        let Some(texture) = self.matching_retained_texture() else {
            return false;
        };
        let (w, h) = (self.scene.width(), self.scene.height());
        let rect = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
        let flip = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, f64::from(h)]);
        self.fill_rect_with_web_gl_texture(
            rect,
            Affine::IDENTITY,
            &texture,
            (u32::from(w), u32::from(h)),
            flip,
            1.0,
            BlendMode::default(),
            peniko::ImageQuality::Low,
        );
        true
    }

    fn fill_glyph_outline(
        &mut self,
        path: &BezPath,
        transform: Affine,
        paint: &VelloScenePaint,
        anti_alias: bool,
        prepare: &dyn Fn(Affine) -> Option<(std::sync::Arc<BezPath>, Affine)>,
    ) {
        super::fill_cached_glyph_outline(self, path, transform, paint, anti_alias, prepare);
    }

    fn fill(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        transform: Affine,
        paint: &VelloScenePaint,
        blend_mode: BlendMode,
        anti_alias: bool,
    ) {
        self.note_draw();
        let is_solid = matches!(paint.brush, VelloSceneBrush::Solid(_));
        let (paint_type, paint_transform) = self.paint(paint, transform);

        self.set_anti_alias(anti_alias);
        self.scene.set_fill_rule(fill_rule);
        self.scene.set_blend_mode(BlendMode::default());

        with_prepared(path, transform, |path, path_transform| {
            if blend_mode.is_destructive() {
                // The scene refuses a destructive composition of a shape that
                // is not isolated. A layer that is clipped to the shape and
                // holds the paint everywhere composes the same pixels: inside
                // the shape the paint by the mode, outside it nothing, and on
                // the edge each by the coverage of the edge.
                self.scene.set_transform(path_transform);
                self.scene.push_layer(Some(path), Some(blend_mode), None, None, None);

                let target = Rect::new(0.0, 0.0, f64::from(self.scene.width()), f64::from(self.scene.height()));
                self.scene.set_transform(Affine::IDENTITY);
                self.scene.set_fill_rule(Fill::NonZero);
                self.scene.set_paint(paint_type);
                if !is_solid {
                    self.scene.set_paint_transform(paint_transform);
                }
                self.scene.fill_rect(&target);
                self.scene.pop_layer();
                return;
            }

            // The scene places a paint by the transform of the path times the
            // transform of the paint.
            self.scene.set_transform(path_transform);
            self.scene.set_paint(paint_type);
            if !is_solid {
                let relative_paint_transform = match path_transform == transform {
                    true => paint.transform,
                    false => paint_transform,
                };
                self.scene.set_paint_transform(relative_paint_transform);
            }
            self.scene.set_blend_mode(blend_mode);
            self.scene.fill_path(path);
            self.scene.set_blend_mode(BlendMode::default());
        });
    }

    fn fill_rect(
        &mut self,
        rect: kurbo::Rect,
        transform: Affine,
        paint: &VelloScenePaint,
        blend_mode: BlendMode,
        anti_alias: bool,
    ) {
        if blend_mode.is_destructive() {
            self.fill(&rect.to_path(0.1), Fill::NonZero, transform, paint, blend_mode, anti_alias);
            return;
        }
        let Some((rect, rect_transform)) = axis_aligned_rect(rect, transform, anti_alias) else {
            self.fill(&rect.to_path(0.1), Fill::NonZero, transform, paint, blend_mode, anti_alias);
            return;
        };

        self.note_draw();
        let is_solid = matches!(paint.brush, VelloSceneBrush::Solid(_));
        let (paint_type, paint_transform) = self.paint(paint, transform);

        self.set_anti_alias(true);
        self.scene.set_transform(rect_transform);
        self.scene.set_paint(paint_type);
        if !is_solid {
            let relative_paint_transform = match rect_transform == transform {
                true => paint.transform,
                false => paint_transform,
            };
            self.scene.set_paint_transform(relative_paint_transform);
        }
        self.scene.set_blend_mode(blend_mode);
        self.scene.fill_rect(&rect);
        self.scene.set_blend_mode(BlendMode::default());
    }

    fn stroke(&mut self, path: &BezPath, stroke: &Stroke, transform: Affine, paint: &VelloScenePaint, anti_alias: bool) {
        // As in the CPU mode: the outline of the stroke, made here to the
        // tolerance of the sinks at the scale of the transform.
        let scale = transform.determinant().abs().sqrt();
        if !(scale.is_finite() && scale > 0.0) {
            return;
        }
        let outline = stroke_outline(path, stroke, scale);

        self.fill(&outline, Fill::NonZero, transform, paint, BlendMode::default(), anti_alias);
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &VelloSceneGlyphRun<'_>,
        transform: Affine,
        paint: &VelloScenePaint,
        anti_alias: bool,
    ) {
        if glyph_run.glyphs.is_empty() || !(glyph_run.font_size.is_finite() && glyph_run.font_size > 0.0) {
            return;
        }

        self.note_draw();
        let _perf = crate::perf::scope(crate::perf::Phase::GlyphRun, glyph_run.glyphs.len() as u64);

        // As the CPU mode draws a run, with the glyph renderer both scenes
        // share (`glifo`); see there for the bold simulation and hinting.
        let (paint_type, _) = self.paint(paint, transform);
        self.set_anti_alias(anti_alias);
        self.scene.set_blend_mode(BlendMode::default());
        self.scene.set_transform(transform);
        self.scene.set_fill_rule(Fill::NonZero);
        self.scene.set_paint(paint_type);
        self.scene.set_paint_transform(paint.transform);

        let emboldened = glyph_run.embolden > 0.0;
        let scene = &mut self.scene;

        // The glyphs are prepared with what the renderer of the canvas
        // keeps between frames. A canvas whose renderer was released draws
        // nothing any more, glyphs included.
        self.gpu.with_glyph_resources(|resources, bitmap_strikes| {
            let use_atlas = anti_alias
                || *bitmap_strikes
                    .entry((glyph_run.font.data.id(), glyph_run.font.index))
                    .or_insert_with(|| has_bitmap_strikes(glyph_run.font));

            let mut builder = scene
                .glyph_run(resources, glyph_run.font)
                .font_size(glyph_run.font_size)
                .normalized_coords(glyph_run.normalized_coords)
                .hint(glyph_run.hint && !emboldened);

            if emboldened {
                let amount = glyph_run.embolden * glyph_run.units_per_em.max(1) as f64 / glyph_run.font_size as f64;
                builder = builder.font_embolden(FontEmbolden::new(Diagonal2::new(amount, amount)));
            }

            if glyph_run.skew != 0.0 {
                builder = builder.glyph_transform(Affine::skew(glyph_run.skew, 0.0));
            }

            // Use the glyph atlas for antialiased outline glyphs (matching
            // VelloHybridSceneSink) and bitmap-strike fonts so repeated glyphs
            // are rasterized once and blitted from the atlas instead of
            // tessellated on CPU every frame.
            if use_atlas {
                builder = builder.atlas_cache(true);
            }

            // A glyph the renderer has no representation of is left out by
            // it and reported: the rest of the run is drawn.
            let _ = builder
                .fill_glyphs(glyph_run.glyphs.iter().map(|glyph| Glyph { id: glyph.id, x: glyph.x, y: glyph.y }));
        });
    }

    fn push_clip(&mut self, path: &BezPath, fill_rule: Fill, transform: Affine, anti_alias: bool) {
        self.open_clips += 1;
        self.set_anti_alias(anti_alias);
        self.scene.set_fill_rule(fill_rule);
        with_prepared(path, transform, |path, path_transform| {
            self.scene.set_transform(path_transform);
            self.scene.push_clip_path(path);
        });
    }

    fn push_clip_rect(&mut self, rect: kurbo::Rect, transform: Affine, anti_alias: bool) {
        let Some((rect, rect_transform)) = axis_aligned_rect(rect, transform, anti_alias) else {
            self.push_clip(&rect.to_path(0.1), Fill::NonZero, transform, anti_alias);
            return;
        };

        self.open_clips += 1;
        self.set_anti_alias(true);
        self.scene.set_transform(rect_transform);
        self.scene.push_clip_rect(&rect);
    }

    fn pop_clip(&mut self) {
        self.open_clips = self.open_clips.saturating_sub(1);
        if self.retained_cleared.is_some() && self.open_clips < self.retained_clip_depth {
            self.exited_retained_clip = true;
        }
        self.scene.pop_clip();
    }

    fn push_layer(&mut self, blend_mode: BlendMode, opacity: f32) {
        self.scene.push_layer(None, Some(blend_mode), Some(opacity), None, None);
    }

    fn pop_layer(&mut self) {
        self.scene.pop_layer();
    }

    fn render_to_pixels(&mut self, _pixels: &mut [u8]) {
        // Nothing asks for it: a target in memory gets a scene of the CPU
        // mode (`scene::create_scene_sink`), and this sink is made by the
        // render target of a canvas alone. The pixels stay as they were.
        log_render_failure(
            "The scene of a canvas is rendered into the drawing buffer of the canvas, not into memory (stage 9 of \
             docs/porting/vello-backend.md)",
        );
    }

    fn render_to_canvas(&mut self) -> Result<(), String> {
        let (width, height) = (self.scene.width(), self.scene.height());
        let retained_cleared = self.retained_cleared.take();
        let unbounded = self.unbounded_after_retain;
        let drew_any = self.drew_any;

        let rendered = if let Some(cleared) = retained_cleared {
            if let Some(last_frame) = self.matching_retained_texture() {
                if !drew_any && cleared.is_empty() {
                    // Nothing changed on this frame: re-present the retained GPU snapshot directly.
                    self.gpu.blit_texture_to_canvas(&last_frame, (width, height));
                    Ok(())
                } else if !unbounded && !cleared.is_empty() {
                    // Dirty-rect fast path: render only the changed region into the canvas,
                    // blit those rectangles into the retained GPU snapshot, and present it.
                    let res = self.gpu.render(&self.scene, &self.images, &self.textures);
                    if res.is_ok() {
                        let covers_all = cleared
                            .iter()
                            .any(|r| r.x0 == 0 && r.y0 == 0 && r.x1 >= width && r.y1 >= height);
                        if covers_all {
                            // Full-canvas dirty clear: the canvas already holds the complete
                            // new frame, so only snapshot it into `last_frame` (1 blit instead of 2).
                            self.gpu.blit_canvas_to_texture(&last_frame, (width, height));
                        } else {
                            self.gpu.blit_dirty_rects_and_present(&last_frame, (width, height), &cleared);
                        }
                    }
                    res
                } else {
                    // Unbounded draw after popping the retained clip (or drawing without cleared
                    // rects): composite the rendered scene over the cleared retained snapshot via
                    // a 2-quad scene pass.
                    let res = self.gpu.render(&self.scene, &self.images, &self.textures);
                    if res.is_ok() {
                        let overlay = self.gpu.acquire_texture(u32::from(width), u32::from(height))?;
                        self.gpu.blit_canvas_to_texture(&overlay, (width, height));
                        if !cleared.is_empty() {
                            self.gpu.clear_texture_rects(&last_frame, (width, height), &cleared);
                        }
                        let mut comp = VelloWebGlSceneSink::new(self.gpu.clone(), width, height);
                        let rect = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
                        let flip = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, f64::from(height)]);
                        let size = (u32::from(width), u32::from(height));
                        comp.fill_rect_with_web_gl_texture(
                            rect, Affine::IDENTITY, &last_frame, size, flip, 1.0, BlendMode::default(),
                            peniko::ImageQuality::Low,
                        );
                        comp.fill_rect_with_web_gl_texture(
                            rect, Affine::IDENTITY, &overlay, size, flip, 1.0, BlendMode::default(),
                            peniko::ImageQuality::Low,
                        );
                        let comp_res = self.gpu.render(&comp.scene, &comp.images, &comp.textures);
                        if comp_res.is_ok() {
                            self.gpu.blit_canvas_to_texture(&last_frame, (width, height));
                        }
                        comp_res
                    } else {
                        res
                    }
                }
            } else {
                self.gpu.render(&self.scene, &self.images, &self.textures)
            }
        } else {
            let res = self.gpu.render(&self.scene, &self.images, &self.textures);
            if res.is_ok() {
                if let Some(slot) = &self.retained_frame {
                    let existing = {
                        let guard = slot.borrow();
                        guard
                            .as_ref()
                            .filter(|(_, w, h)| *w == width && *h == height)
                            .map(|(tex, _, _)| tex.clone())
                    };
                    let target = match existing {
                        Some(tex) => Some(tex),
                        None => self.gpu.acquire_texture(u32::from(width), u32::from(height)).ok(),
                    };
                    if let Some(tex) = target {
                        self.gpu.blit_canvas_to_texture(&tex, (width, height));
                        *slot.borrow_mut() = Some((tex, width, height));
                    }
                }
            }
            res
        };

        // The textures of the frame are the pool's again; what no frame uses is let go.
        self.textures.clear();
        self.gpu.trim_textures();
        rendered
    }

    fn web_gl_gpu(&self) -> Option<Rc<VelloWebGlGpu>> {
        Some(self.gpu.clone())
    }

    fn fill_rect_with_web_gl_texture(
        &mut self,
        rect: kurbo::Rect,
        transform: Affine,
        texture: &Rc<VelloWebGlTexture>,
        size: (u32, u32),
        texture_transform: Affine,
        alpha: f32,
        blend_mode: BlendMode,
        quality: peniko::ImageQuality,
    ) {
        if blend_mode.is_destructive() {
            self.fill_with_web_gl_texture(
                &rect.to_path(0.1),
                transform,
                texture,
                size,
                texture_transform,
                alpha,
                blend_mode,
                quality,
            );
            return;
        }
        let Some((rect, rect_transform)) = axis_aligned_rect(rect, transform, false) else {
            self.fill_with_web_gl_texture(
                &rect.to_path(0.1),
                transform,
                texture,
                size,
                texture_transform,
                alpha,
                blend_mode,
                quality,
            );
            return;
        };

        self.note_draw();
        let limit = u32::from(u16::MAX);
        let paint_type = PaintType::Image(ImageBrush {
            image: ImageSource::ExternalTexture {
                id: texture.id,
                source_region: RectU16 {
                    x0: 0,
                    y0: 0,
                    x1: size.0.min(texture.width).min(limit) as u16,
                    y1: size.1.min(texture.height).min(limit) as u16,
                },
                may_have_transparency: true,
            },
            sampler: ImageSampler {
                x_extend: peniko::Extend::Pad,
                y_extend: peniko::Extend::Pad,
                quality,
                alpha,
            },
        });
        let relative_paint_transform = match rect_transform == transform {
            true => texture_transform,
            false => transform * texture_transform,
        };
        self.set_anti_alias(true);
        self.scene.set_transform(rect_transform);
        self.scene.set_paint(paint_type);
        self.scene.set_paint_transform(relative_paint_transform);
        self.scene.set_blend_mode(blend_mode);
        self.scene.fill_rect(&rect);
        self.scene.set_blend_mode(BlendMode::default());
        if !self.textures.iter().any(|held| Rc::ptr_eq(held, texture)) {
            self.textures.push(texture.clone());
        }
    }

    fn fill_with_web_gl_texture(
        &mut self,
        path: &BezPath,
        transform: Affine,
        texture: &Rc<VelloWebGlTexture>,
        size: (u32, u32),
        texture_transform: Affine,
        alpha: f32,
        blend_mode: BlendMode,
        quality: peniko::ImageQuality,
    ) {
        self.note_draw();
        let limit = u32::from(u16::MAX);
        let paint_type = PaintType::Image(ImageBrush {
            image: ImageSource::ExternalTexture {
                id: texture.id,
                source_region: RectU16 {
                    x0: 0,
                    y0: 0,
                    x1: size.0.min(texture.width).min(limit) as u16,
                    y1: size.1.min(texture.height).min(limit) as u16,
                },
                may_have_transparency: true,
            },
            sampler: ImageSampler {
                x_extend: peniko::Extend::Pad,
                y_extend: peniko::Extend::Pad,
                quality,
                alpha,
            },
        });

        self.set_anti_alias(false);
        self.scene.set_fill_rule(Fill::NonZero);
        self.scene.set_blend_mode(BlendMode::default());
        with_prepared(path, transform, |path, path_transform| {
            // As `fill` places a paint: by the transform of the path times the one of the paint.
            let relative_paint_transform = match path_transform == transform {
                true => texture_transform,
                false => transform * texture_transform,
            };
            if blend_mode.is_destructive() {
                // As `fill` composes a destructive mode: a layer clipped to the shape that holds the
                // paint everywhere.
                self.scene.set_transform(path_transform);
                self.scene.push_layer(Some(path), Some(blend_mode), None, None, None);
                let target = Rect::new(0.0, 0.0, f64::from(self.scene.width()), f64::from(self.scene.height()));
                self.scene.set_transform(Affine::IDENTITY);
                self.scene.set_paint(paint_type);
                self.scene.set_paint_transform(transform * texture_transform);
                self.scene.fill_rect(&target);
                self.scene.pop_layer();
            } else {
                self.scene.set_transform(path_transform);
                self.scene.set_paint(paint_type);
                self.scene.set_paint_transform(relative_paint_transform);
                self.scene.set_blend_mode(blend_mode);
                self.scene.fill_path(path);
                self.scene.set_blend_mode(BlendMode::default());
            }
        });
        if !self.textures.iter().any(|held| Rc::ptr_eq(held, texture)) {
            self.textures.push(texture.clone());
        }
    }

    fn render_to_web_gl_texture(&mut self, area: (u32, u32, u32, u32)) -> Result<Rc<VelloWebGlTexture>, String> {
        let rendered = self.gpu.render_to_texture(&self.scene, &self.images, &self.textures, area);
        self.textures.clear();
        rendered
    }

    fn filter_capabilities(&self) -> crate::scene::VelloSceneFilterCapabilities {
        // The closed form of the renderer. Its filter layers stay unused: the layers with an
        // effect have their own passes on this context.
        crate::scene::VelloSceneFilterCapabilities { filter_layers: false, blurred_rounded_rects: true }
    }

    fn fill_blurred_rounded_rect(
        &mut self,
        rect: Rect,
        radius: f64,
        std_deviation: f64,
        invert: bool,
        transform: Affine,
        color: peniko::color::AlphaColor<peniko::color::Srgb>,
    ) {
        self.note_draw();
        self.set_anti_alias(true);
        self.scene.set_blend_mode(BlendMode::default());
        self.scene.set_paint(PaintType::Solid(color));
        self.scene.set_paint_transform(Affine::IDENTITY);
        self.scene.set_transform(transform);
        self.scene.set_fill_rule(Fill::NonZero);
        self.scene.fill_blurred_rounded_rect(&rect, radius as f32, closed_form_std_dev(std_deviation) as f32, invert);
    }
}
