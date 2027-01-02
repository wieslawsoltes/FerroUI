use crate::drawing_context_impl::{CreateInfo, DrawingContextImpl, FrameEnd};
use crate::gpu::{
    drawable_image, flush_standalone, needs_mipmaps, ISkiaGpu, ISkiaGpuRenderSession, ISkiaGrContext, ISkiaSurface, OpenFrame,
};
use crate::helpers::image_saving_helper;
use crate::helpers::pixel_format_helper;
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::immutable_bitmap::ImmutableBitmap;
use crate::text_rendering_settings::TextRenderingSettings;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, LtrbPixelRect, MovedPixels, PixelFormat, RenderTargetProperties,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{
    images, surfaces, AlphaType, Canvas, ClipOp, Data, IRect, Image, ImageInfo, Paint, Rect, SamplingOptions, Surface,
    SurfaceProps,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::rc::Rc;

/// A plain Skia surface as a GPU surface that cannot be blitted.
struct SkiaSurfaceWrapper {
    surface: RefCell<Option<Surface>>,
}

impl ISkiaSurface for SkiaSurfaceWrapper {
    fn surface(&self) -> Surface {
        self.surface.borrow().clone().expect("SkiaSurfaceWrapper has been disposed")
    }

    fn can_blit(&self) -> bool {
        false
    }

    fn blit(&self, _canvas: &Canvas) {
        panic!("Blitting is not supported by this surface");
    }

    fn move_pixels(&self, moves: &[MovedPixels]) -> bool {
        moves.is_empty() || move_pixels_by_copy(&mut self.surface(), moves)
    }

    fn dispose(&self) {
        self.surface.borrow_mut().take();
    }
}

/// So many rows of a surface in memory are copied at a time: the copy stays in the caches of the processor.
const ROWS_IN_MEMORY: i32 = 32;

/// Moves pixels of `surface` to another place in it (`ISkiaSurface::move_pixels`), where the surface is: Skia
/// copies the rectangles, on the GPU for a surface of a GPU context, and draws the copies back without a filter
/// and without blending. `false`, having moved nothing, when Skia cannot copy one of them.
///
/// On the GPU the copy is of the whole rectangle and not of the part that is kept, which has another size in every
/// frame of a scroll that slows down: the textures of one size are the same one, taken out of the cache of the
/// context and given back. In memory it is of a few rows at a time, those first whose place is not read any more.
#[doc(hidden)]
pub fn move_pixels_by_copy(surface: &mut Surface, moves: &[MovedPixels]) -> bool {
    let (width, height) = (surface.width(), surface.height());
    let is_inside = |area: &LtrbPixelRect| area.left >= 0 && area.top >= 0 && area.right <= width && area.bottom <= height;
    // Skia trims what is asked for to the surface, and the copy would then begin at another pixel.
    if !moves.iter().all(|moved| moved.kept().is_none() || is_inside(&moved.area)) {
        return false;
    }
    if surface.peek_pixels().is_some() {
        moves.iter().filter_map(|moved| Some((moved.kept()?, moved.by))).for_each(|(kept, by)| move_rows(surface, kept, by));
        return true;
    }
    let mut copies = Vec::with_capacity(moves.len());
    for moved in moves {
        let Some(kept) = moved.kept() else { continue };
        let Some(copy) = surface.image_snapshot_with_bounds(rect_of(&moved.area)) else { return false };
        copies.push((copy, kept, (moved.area.left + moved.by.0, moved.area.top + moved.by.1)));
    }
    for (copy, kept, to) in &copies {
        draw_moved(surface.canvas(), copy, kept, *to);
    }
    true
}

/// Moves the pixels of a surface in memory that are at `kept` afterwards. The rows that move up go from the top to the bottom, and those that move down
/// from the bottom to the top: none is written before it was read.
fn move_rows(surface: &mut Surface, kept: LtrbPixelRect, by: (i32, i32)) {
    let count = (kept.height() + ROWS_IN_MEMORY - 1) / ROWS_IN_MEMORY;
    for at in 0..count {
        let at = if by.1 > 0 { count - 1 - at } else { at };
        let top = kept.top + at * ROWS_IN_MEMORY;
        let rows = LtrbPixelRect::new(kept.left, top, kept.right, kept.bottom.min(top + ROWS_IN_MEMORY));
        let from = LtrbPixelRect::new(rows.left - by.0, rows.top - by.1, rows.right - by.0, rows.bottom - by.1);
        let copy = surface.image_snapshot_with_bounds(rect_of(&from)).expect("the rows are in the surface");
        draw_moved(surface.canvas(), &copy, &rows, (rows.left, rows.top));
    }
}

/// Draws a copy at `to`, where it is in `kept`: its pixels as they are.
fn draw_moved(canvas: &Canvas, copy: &Image, kept: &LtrbPixelRect, to: (i32, i32)) {
    let mut replace = Paint::default();
    replace.set_blend_mode(skia_safe::BlendMode::Src);
    let saved = canvas.save();
    canvas.reset_matrix();
    canvas.clip_irect(rect_of(kept), ClipOp::Intersect);
    canvas.draw_image_with_sampling_options(copy, (to.0 as f32, to.1 as f32), SamplingOptions::default(), Some(&replace));
    canvas.restore_to_count(saved);
}

fn rect_of(rect: &LtrbPixelRect) -> IRect {
    IRect::new(rect.left, rect.top, rect.right, rect.bottom)
}

/// Whether a layer of `size` pixels covers all of `canvas`: the canvas is no larger, has no
/// layer saved on it and no clip (its device clip is all of it). Only then does drawing the layer
/// with the `Src` blend mode give the pixels of a clear and the layer over it.
pub(crate) fn covers(canvas: &Canvas, size: (i32, i32)) -> bool {
    let base = canvas.base_layer_size();
    canvas.save_count() == 1
        && (base.width, base.height) == size
        && canvas.device_clip_bounds() == Some(skia_safe::IRect::from_wh(size.0, size.1))
}

/// Create info of a [`SurfaceRenderTarget`].
#[derive(Clone, Default)]
pub struct SurfaceRenderTargetCreateInfo {
    /// Width of a render target.
    pub width: i32,

    /// Height of a render target.
    pub height: i32,

    /// Dpi used when rendering to a surface.
    pub dpi: Vector,

    /// Pixel format of a render target.
    pub format: Option<PixelFormat>,

    /// Render text without LCD (subpixel) rendering.
    pub disable_text_lcd_rendering: bool,

    /// How text is rendered on the surface: its surface properties and the
    /// default antialiasing of text. A layer takes the settings of the
    /// surface it is created for; an offscreen surface the defaults.
    pub text_rendering: TextRenderingSettings,

    /// GPU-accelerated context (optional).
    pub gr_context: Option<Rc<dyn ISkiaGrContext>>,

    /// The GPU that owns the context (optional).
    pub gpu: Option<Rc<dyn ISkiaGpu>>,

    /// The text rendering of the frame the render target of a window draws now, for a layer
    /// created for that render target (optional): the layer reports itself corrupted once the
    /// frame's settings are not the ones it was created with, so that the composition target
    /// creates it again (a FerroUI addition, docs/porting/text-rendering.md, section 7).
    pub frame_text_rendering: Option<Rc<Cell<TextRenderingSettings>>>,

    /// The render session the target is created during (optional).
    pub session: Option<Rc<dyn ISkiaGpuRenderSession>>,

    /// Never ask the GPU for a surface of its own making.
    pub disable_manual_fbo: bool,

    /// Apply the DPI as a hidden transform when drawing.
    pub use_scaled_drawing: bool,
}

/// Skia render target that writes to a surface.
pub struct SurfaceRenderTarget {
    use_scaled_drawing: bool,
    use_opacity_save_layer: Option<bool>,
    surface: Rc<dyn ISkiaSurface>,
    disable_lcd_rendering: bool,
    text_rendering: TextRenderingSettings,
    frame_text_rendering: Option<Rc<Cell<TextRenderingSettings>>>,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    flush_on_frame_end: bool,
    dpi: Vector,
    pixel_size: PixelSize,
    version: Rc<Cell<i32>>,
}

impl SurfaceRenderTarget {
    /// Creates a surface render target.
    ///
    /// # Panics
    /// Panics when the surface cannot be created.
    pub fn new(create_info: SurfaceRenderTargetCreateInfo) -> Self {
        let pixel_size = PixelSize::new(create_info.width, create_info.height);
        let props = create_info.text_rendering.surface_props();

        let mut surface: Option<Rc<dyn ISkiaSurface>> = None;

        if !create_info.disable_manual_fbo {
            if let Some(gpu) = &create_info.gpu {
                surface = gpu.try_create_surface(pixel_size, create_info.session.as_ref(), &props);
            }
        }

        if surface.is_none() {
            if let Some(sk_surface) = Self::create_surface(
                create_info.gr_context.as_deref(),
                pixel_size.width,
                pixel_size.height,
                create_info.format,
                &props,
            ) {
                surface = Some(Rc::new(SkiaSurfaceWrapper { surface: RefCell::new(Some(sk_surface)) }));
            }
        }

        let surface = surface.unwrap_or_else(|| panic!("Failed to create Skia render target surface"));

        Self::with_surface(create_info, surface)
    }

    /// A render target that writes to `surface`, which has the size and the text rendering
    /// `create_info` states.
    #[doc(hidden)]
    pub fn with_surface(create_info: SurfaceRenderTargetCreateInfo, surface: Rc<dyn ISkiaSurface>) -> Self {
        let pixel_size = PixelSize::new(create_info.width, create_info.height);

        Self {
            use_scaled_drawing: create_info.use_scaled_drawing,
            use_opacity_save_layer: None,
            surface,
            disable_lcd_rendering: create_info.disable_text_lcd_rendering,
            text_rendering: create_info.text_rendering,
            frame_text_rendering: create_info.frame_text_rendering,
            gr_context: create_info.gr_context,
            gpu: create_info.gpu,
            flush_on_frame_end: false,
            dpi: create_info.dpi,
            pixel_size,
            version: Rc::new(Cell::new(1)),
        }
    }

    /// Configures whether disposing a drawing context flushes the owning GPU context (used for
    /// standalone offscreen render targets that have no window render session), unless a frame that is
    /// drawn meanwhile does it ([`flush_standalone`]).
    pub(crate) fn with_flush_on_frame_end(mut self, flush: bool) -> Self {
        self.flush_on_frame_end = flush;
        self
    }

    /// Explicitly configures `use_opacity_save_layer` for drawing contexts created by this surface.
    pub fn with_use_opacity_save_layer(mut self, use_opacity_save_layer: bool) -> Self {
        self.use_opacity_save_layer = Some(use_opacity_save_layer);
        self
    }

    /// The properties of this render target.
    pub fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties::default()
    }

    /// Creates the backing surface: on the GPU when a GPU context is given,
    /// in memory otherwise.
    fn create_surface(
        gpu: Option<&dyn ISkiaGrContext>,
        width: i32,
        height: i32,
        format: Option<PixelFormat>,
        props: &SurfaceProps,
    ) -> Option<Surface> {
        let image_info = Self::make_image_info(width, height, format);

        match gpu {
            Some(gpu) => gpu.create_surface(&image_info, props),
            None => surfaces::raster(&image_info, None, Some(props)),
        }
    }

    /// Makes the image info of the backing surface. A surface is at least one
    /// pixel in each direction.
    fn make_image_info(width: i32, height: i32, format: Option<PixelFormat>) -> ImageInfo {
        let color_type = pixel_format_helper::resolve_color_type(format);

        ImageInfo::new((width.max(1), height.max(1)), color_type, AlphaType::Premul, None)
    }

    /// Creates a Skia image from a snapshot of the surface.
    pub fn snapshot_image(&self) -> Image {
        self.surface.surface().image_snapshot()
    }

    /// Whether the render target lives on a GPU context and can only be used
    /// with it.
    pub fn has_render_context_affinity(&self) -> bool {
        self.gr_context.is_some()
    }

    /// The surface as an image for a blit onto `context`. Where that draws on a surface of the same context as this one is of,
    /// nothing is copied for it. A picture that is recorded is drawn later, and gets a snapshot.
    fn image_for_blit(&self, context: &DrawingContextImpl) -> Image {
        let own = self.gr_context.as_ref();
        match context.gr_context() {
            Some(gr_context)
                if context.surface().is_some() && own.is_some_and(|own| std::ptr::addr_eq(Rc::as_ptr(own), Rc::as_ptr(gr_context))) =>
            {
                gr_context.image_of_surface(&mut self.surface.surface())
            }
            // The snapshot of an in-memory layer is a raster image, which the canvas of a GPU
            // context may draw in another form only.
            gr_context => drawable_image(gr_context.map(|gr_context| &**gr_context), self.snapshot_image(), false),
        }
    }

    fn create_raster_snapshot(&self) -> Option<Image> {
        let gr_context = self.gr_context.as_ref()?;
        gr_context.snapshot_to_raster(&mut self.surface.surface())
    }

    /// The pixels of the surface as an image in memory, read from the
    /// surface itself: what a shared snapshot of a GPU surface is made of
    /// when its context could not copy it
    /// ([`snapshot_to_raster`](ISkiaGrContext::snapshot_to_raster)). A
    /// surface that cannot be read either (its context is lost) gives an
    /// image of its size that is transparent, which is what such a surface
    /// shows.
    ///
    /// # Panics
    /// Panics when Skia cannot make an image of the size of the surface.
    fn read_raster_snapshot(&self) -> Image {
        let mut surface = self.surface.surface();
        let info = surface.image_info().with_alpha_type(AlphaType::Premul);
        let row_bytes = info.min_row_bytes();
        let mut pixels = vec![0u8; row_bytes * info.height().max(0) as usize];
        if !surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)) {
            pixels.fill(0);
        }
        images::raster_from_data(&info, Data::new_copy(&pixels), row_bytes)
            .unwrap_or_else(|| panic!("Unable to create an image of the pixels of the surface."))
    }

    /// Creates a bitmap with a copy of the contents that can be used without
    /// the GPU context.
    ///
    /// # Panics
    /// Panics when the render target has no render context affinity or its
    /// contents cannot be read back.
    pub fn create_non_affined_snapshot(&self) -> std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl> {
        if !self.has_render_context_affinity() {
            panic!("The render target has no render context affinity");
        }

        let image = self.create_raster_snapshot().unwrap_or_else(|| panic!("Unable to read back the render target"));
        std::sync::Arc::new(ImmutableBitmap::from_image(image, None))
    }
}

impl IBitmapImpl for SurfaceRenderTarget {
    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        self.version.get()
    }

    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        let image = match self.create_raster_snapshot() {
            Some(image) => image,
            None => self.snapshot_image(),
        };
        image_saving_helper::save_image(&image, stream, options)
    }

    fn dispose(&self) {
        self.surface.dispose();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Drop for SurfaceRenderTarget {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl IDrawingContextLayerImpl for SurfaceRenderTarget {
    fn blit(&self, context: &mut dyn IDrawingContextImpl) {
        if context.try_blit_layer(self) {
            return;
        }
        let context = context
            .as_any_mut()
            .downcast_mut::<DrawingContextImpl>()
            .unwrap_or_else(|| panic!("The layer can only be blitted onto a drawing context of the Skia backend"));
        if self.surface.can_blit() {
            self.surface.blit(context.canvas());
        } else {
            let image = self.image_for_blit(context);
            let canvas = context.canvas();
            let old_matrix = canvas.local_to_device();
            canvas.reset_matrix();
            canvas.draw_image_with_sampling_options(image, (0.0, 0.0), SamplingOptions::default(), None);
            canvas.set_matrix(&old_matrix);
        }
    }

    fn can_blit(&self) -> bool {
        true
    }

    /// The layer replaces the pixels of a canvas it covers: drawn with the `Src` blend mode, as
    /// [`blit`](IDrawingContextLayerImpl::blit) draws it over a transparent canvas.
    fn blit_replacing(&self, context: &mut dyn IDrawingContextImpl) -> bool {
        let Some(context) = context.as_any_mut().downcast_mut::<DrawingContextImpl>() else {
            return false;
        };
        let size = self.pixel_size();
        if !covers(context.canvas(), (size.width, size.height)) {
            return false;
        }
        if self.surface.can_blit() {
            return self.surface.blit_replacing(context.canvas());
        }
        let image = self.image_for_blit(context);
        let canvas = context.canvas();
        let mut paint = Paint::default();
        paint.set_blend_mode(skia_safe::BlendMode::Src);
        let old_matrix = canvas.local_to_device();
        canvas.reset_matrix();
        canvas.draw_image_with_sampling_options(image, (0.0, 0.0), SamplingOptions::default(), Some(&paint));
        canvas.set_matrix(&old_matrix);
        true
    }

    fn move_pixels(&self, moves: &[MovedPixels]) -> bool {
        self.surface.move_pixels(moves)
    }

    fn set_frame_dirty_rows(&self, rows: Option<(i32, i32)>) {
        self.surface.set_frame_dirty_rows(rows);
    }

    fn record_in_bands(
        &self,
        dirty_rows: Option<(i32, i32)>,
        draw_band: &mut dyn FnMut(ferroui_rendering_contracts::platform::LtrbRect, &mut dyn IDrawingContextImpl),
    ) -> bool {
        let frame = self.gr_context.clone().map(OpenFrame::on);
        let handled = self.surface.record_in_bands(dirty_rows, &mut |(left, top, right, bottom), canvas| {
            let create_info = CreateInfo {
                canvas: Some(canvas),
                surface: None,
                dpi: self.dpi,
                scale_drawing_to_dpi: self.use_scaled_drawing,
                disable_subpixel_text_rendering: self.disable_lcd_rendering,
                text_rendering: self.text_rendering,
                frame_text_rendering: self.frame_text_rendering.clone(),
                gr_context: self.gr_context.clone(),
                gpu: self.gpu.clone(),
                ..CreateInfo::default()
            };
            let mut context = DrawingContextImpl::with_frame_end_and_opacity_save_layer(
                create_info,
                Vec::new(),
                None,
                self.use_opacity_save_layer,
            );
            draw_band(
                ferroui_rendering_contracts::platform::LtrbRect::new(left as f64, top as f64, right as f64, bottom as f64),
                &mut context,
            );
            context.dispose();
        });
        drop(frame);
        if handled {
            self.version.set(self.version.get().wrapping_add(1));
            if let Some(gpu) = self.gpu.as_ref().filter(|_| self.flush_on_frame_end) {
                flush_standalone(&**gpu);
            }
        }
        handled
    }

    fn is_corrupted(&self) -> bool {
        // Deviation (DEVIATIONS.md, Skia backend): a layer of the render target of a window is
        // also stale when the text rendering of the window's frames is no longer the one its
        // surface was created with (the surface properties of a Skia surface are fixed): the
        // platform's parameters changed, or a calibration host replaced the development
        // override. The composition target then creates the layer again, so the change shows
        // in the window from the next frame.
        self.gpu.as_ref().is_some_and(|gpu| gpu.is_lost())
            || self.frame_text_rendering.as_ref().is_some_and(|frame| frame.get() != self.text_rendering)
    }

    fn create_shared_snapshot(&self) -> std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl> {
        let image = match &self.gr_context {
            // The image of a surface of a GPU context belongs to that
            // context and to its thread, and a shared snapshot leaves both
            // (a render thread hands it to the thread that asked): it is
            // always a copy in memory.
            Some(_) => self.create_raster_snapshot().unwrap_or_else(|| self.read_raster_snapshot()),
            None => self.snapshot_image(),
        };
        std::sync::Arc::new(ImmutableBitmap::from_image(image, None))
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        // A surface that records its frames gives the canvas of the frame by
        // itself, and draws the frame when the drawing context is disposed.
        // The end of the frame: the version goes up, and a surface drawn on directly is told the frame ended.
        let mut drawn = None;

        let (canvas, surface) = match self.surface.begin_recorded_frame() {
            Some(canvas) => (Some(canvas), None),
            None => {
                let mut surface = self.surface.surface();
                {
                    let canvas = surface.canvas();
                    canvas.restore_to_count(1);
                    canvas.reset_matrix();
                }
                drawn = Some(self.surface.clone());
                (None, Some(surface))
            }
        };

        let create_info = CreateInfo {
            canvas,
            surface,
            dpi: self.dpi,
            scale_drawing_to_dpi: self.use_scaled_drawing,
            disable_subpixel_text_rendering: self.disable_lcd_rendering,
            text_rendering: self.text_rendering,
            frame_text_rendering: self.frame_text_rendering.clone(),
            gr_context: self.gr_context.clone(),
            gpu: self.gpu.clone(),
            ..CreateInfo::default()
        };

        let flush_gpu = self.flush_on_frame_end.then(|| self.gpu.clone()).flatten();
        let frame_end = FrameEnd::Surface { version: self.version.clone(), drawn, flush_gpu };
        Box::new(DrawingContextImpl::with_frame_end_and_opacity_save_layer(
            create_info,
            Vec::new(),
            Some(frame_end),
            self.use_opacity_save_layer,
        ))
    }

    fn has_pending_frame(&self) -> bool {
        self.surface.has_pending_frame()
    }

    fn complete_pending_frame(&self) {
        self.surface.complete_pending_frame();
    }

    fn draws_ahead_of_target(&self) -> bool {
        self.surface.draws_ahead_of_target()
    }

    #[cfg(feature = "frame-capture")]
    fn compare_frame_matches_on_gpu(
        &self,
        reference: &ferroui_rendering_contracts::platform::SharedBitmapImpl,
        tolerance: u8,
    ) -> Option<bool> {
        self.compare_frame_matches_on_gpu_impl(reference, tolerance)
    }
}

#[cfg(feature = "frame-capture")]
impl SurfaceRenderTarget {
    /// Compares this GPU layer against `reference` using an 8x8 tile-max SkSL shader reduction
    /// on the GPU so matching frames read back only a tiny `<= 64x64` mask instead of the full
    /// framebuffer (#2368).
    fn compare_frame_matches_on_gpu_impl(
        &self,
        reference: &ferroui_rendering_contracts::platform::SharedBitmapImpl,
        tolerance: u8,
    ) -> Option<bool> {
        use crate::runtime_effects::{self, ProgramKind, Uniforms};
        use skia_safe::runtime_effect::ChildPtr;
        use skia_safe::{BlendMode, ColorType, TileMode};

        const DIFF_TILE8_SKSL: &str = r#"
uniform shader actual;
uniform shader reference;
uniform float2 srcSize;
uniform float tol;
half4 main(float2 coord) {
    float2 base = floor(coord) * 8.0;
    for (int dy = 0; dy < 8; ++dy) {
        float y = base.y + float(dy);
        if (y >= srcSize.y) break;
        for (int dx = 0; dx < 8; ++dx) {
            float x = base.x + float(dx);
            if (x >= srcSize.x) break;
            float2 p = float2(x + 0.5, y + 0.5);
            float4 a = floor(float4(actual.eval(p)) * 255.0 + 0.5);
            float4 e = floor(float4(reference.eval(p)) * 255.0 + 0.5);
            float4 d = abs(a - e);
            if (max(max(d.r, d.g), max(d.b, d.a)) > tol) {
                return half4(1.0, 0.0, 0.0, 1.0);
            }
        }
    }
    return half4(0.0, 0.0, 0.0, 0.0);
}
"#;
        const REDUCE_TILE8_SKSL: &str = r#"
uniform shader mask;
uniform float2 srcSize;
half4 main(float2 coord) {
    float2 base = floor(coord) * 8.0;
    for (int dy = 0; dy < 8; ++dy) {
        float y = base.y + float(dy);
        if (y >= srcSize.y) break;
        for (int dx = 0; dx < 8; ++dx) {
            float x = base.x + float(dx);
            if (x >= srcSize.x) break;
            if (mask.eval(float2(x + 0.5, y + 0.5)).r > 0.5) {
                return half4(1.0, 0.0, 0.0, 1.0);
            }
        }
    }
    return half4(0.0, 0.0, 0.0, 0.0);
}
"#;

        let gr_context = self.gr_context.as_ref()?;
        let actual_image = self.snapshot_image();
        let ref_image = reference_skia_image(reference)?;
        let (w, h) = (actual_image.width(), actual_image.height());
        if w <= 0 || h <= 0 || w != ref_image.width() || h != ref_image.height() {
            return None;
        }
        // Only run the fast path on 8-bit RGBA/BGRA premul or opaque images whose colorspace
        // matches so premultiplied RGBA channel deltas match CPU comparison exactly.
        let is_8bit = |ct: ColorType| matches!(ct, ColorType::RGBA8888 | ColorType::BGRA8888);
        if !is_8bit(actual_image.color_type()) || !is_8bit(ref_image.color_type()) {
            return None;
        }
        if actual_image.alpha_type() == AlphaType::Unpremul || ref_image.alpha_type() == AlphaType::Unpremul {
            return None;
        }

        let diff_effect = runtime_effects::compile(ProgramKind::Shader, DIFF_TILE8_SKSL)?;
        let reduce_effect = runtime_effects::compile(ProgramKind::Shader, REDUCE_TILE8_SKSL)?;
        gr_context.effect_comes(&diff_effect);
        gr_context.effect_comes(&reduce_effect);

        let ref_gpu = drawable_image(Some(gr_context.as_ref()), ref_image, false);
        let clamp = (TileMode::Clamp, TileMode::Clamp);
        let nearest = SamplingOptions::default();
        let actual_shader = actual_image.to_shader(clamp, nearest, None)?;
        let ref_shader = ref_gpu.to_shader(clamp, nearest, None)?;

        let mut uniforms = Uniforms::new(&diff_effect);
        uniforms.float2("srcSize", [w as f32, h as f32]).float("tol", f32::from(tolerance) + 0.5);
        let shader = runtime_effects::make_shader(
            &diff_effect,
            &uniforms,
            &[ChildPtr::Shader(actual_shader), ChildPtr::Shader(ref_shader)],
            None,
        )?;

        let props = SurfaceProps::default();
        let mut cur_w = (w + 7) / 8;
        let mut cur_h = (h + 7) / 8;
        let mut cur_surface = gr_context.create_surface(
            &ImageInfo::new((cur_w, cur_h), ColorType::RGBA8888, AlphaType::Premul, None),
            &props,
        )?;
        let mut paint = Paint::default();
        paint.set_blend_mode(BlendMode::Src);
        paint.set_shader(shader);
        cur_surface.canvas().draw_rect(Rect::from_wh(cur_w as f32, cur_h as f32), &paint);

        while cur_w > 64 || cur_h > 64 {
            let prev_image = cur_surface.image_snapshot();
            let prev_shader = prev_image.to_shader(clamp, nearest, None)?;
            let mut red_uniforms = Uniforms::new(&reduce_effect);
            red_uniforms.float2("srcSize", [cur_w as f32, cur_h as f32]);
            let red_shader = runtime_effects::make_shader(
                &reduce_effect,
                &red_uniforms,
                &[ChildPtr::Shader(prev_shader)],
                None,
            )?;
            let next_w = (cur_w + 7) / 8;
            let next_h = (cur_h + 7) / 8;
            let mut next_surface = gr_context.create_surface(
                &ImageInfo::new((next_w, next_h), ColorType::RGBA8888, AlphaType::Premul, None),
                &props,
            )?;
            let mut red_paint = Paint::default();
            red_paint.set_blend_mode(BlendMode::Src);
            red_paint.set_shader(red_shader);
            next_surface.canvas().draw_rect(Rect::from_wh(next_w as f32, next_h as f32), &red_paint);
            cur_surface = next_surface;
            cur_w = next_w;
            cur_h = next_h;
        }

        let small_raster = gr_context.snapshot_to_raster(&mut cur_surface)?;
        let info = ImageInfo::new((cur_w, cur_h), ColorType::RGBA8888, AlphaType::Premul, None);
        let row_bytes = info.min_row_bytes();
        let mut bytes = vec![0u8; row_bytes * cur_h as usize];
        if !small_raster.read_pixels(&info, &mut bytes, row_bytes, (0, 0), skia_safe::image::CachingHint::Disallow) {
            return None;
        }
        // Any non-zero red channel byte means at least one pixel differed in that tile.
        let all_matched = bytes.chunks_exact(4).all(|px| px[0] == 0);
        Some(all_matched)
    }
}

#[cfg(feature = "frame-capture")]
fn reference_skia_image(reference: &ferroui_rendering_contracts::platform::SharedBitmapImpl) -> Option<Image> {
    if let Some(immutable) = reference.as_any().downcast_ref::<ImmutableBitmap>() {
        return Some(immutable.image());
    }
    let readable = reference.as_readable_bitmap()?;
    let lock = readable.lock();
    let size = lock.size();
    let color_type = pixel_format_helper::resolve_color_type(Some(lock.format()));
    let alpha_type = match lock.alpha_format() {
        ferroui_rendering_contracts::platform::AlphaFormat::Opaque => AlphaType::Opaque,
        ferroui_rendering_contracts::platform::AlphaFormat::Premul => AlphaType::Premul,
        ferroui_rendering_contracts::platform::AlphaFormat::Unpremul => AlphaType::Unpremul,
    };
    let info = ImageInfo::new((size.width, size.height), color_type, alpha_type, None);
    let row_bytes = lock.row_bytes() as usize;
    let len = row_bytes.checked_mul(size.height.max(0) as usize)?;
    // SAFETY: locked framebuffer holds `row_bytes * height` readable bytes until `lock` drops.
    let pixels = unsafe { std::slice::from_raw_parts(lock.address().cast_const(), len) };
    images::raster_from_data(&info, Data::new_copy(pixels), row_bytes)
}

impl IDrawableBitmapImpl for SurfaceRenderTarget {
    fn draw(
        &self,
        gr_context: Option<&dyn ISkiaGrContext>,
        canvas: &Canvas,
        source_rect: &Rect,
        dest_rect: &Rect,
        sampling_options: SamplingOptions,
        paint: &Paint,
    ) {
        // The snapshot of a surface of the context lives on the GPU already;
        // the one of an in-memory surface does not.
        let image = drawable_image(gr_context, self.snapshot_image(), needs_mipmaps(&sampling_options));
        canvas.draw_image_rect_with_sampling_options(
            image,
            Some((source_rect, SrcRectConstraint::Fast)),
            dest_rect,
            sampling_options,
            paint,
        );
    }
}
