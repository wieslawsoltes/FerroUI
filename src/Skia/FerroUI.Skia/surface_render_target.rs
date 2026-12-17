use crate::drawing_context_impl::{CreateInfo, DrawingContextImpl, FrameEnd};
use crate::gpu::{drawable_image, needs_mipmaps, ISkiaGpu, ISkiaGpuRenderSession, ISkiaGrContext, ISkiaSurface};
use crate::helpers::image_saving_helper;
use crate::helpers::pixel_format_helper;
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::immutable_bitmap::ImmutableBitmap;
use crate::text_rendering_settings::TextRenderingSettings;
use ferroui_base::media::imaging::BitmapEncoderOptions;
use ferroui_base::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, PixelFormat, RenderTargetProperties,
};
use ferroui_base::{PixelSize, Vector};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{
    images, surfaces, AlphaType, Canvas, Data, Image, ImageInfo, Paint, Rect, SamplingOptions, Surface, SurfaceProps,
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

    fn dispose(&self) {
        self.surface.borrow_mut().take();
    }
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
    pub(crate) fn with_surface(create_info: SurfaceRenderTargetCreateInfo, surface: Rc<dyn ISkiaSurface>) -> Self {
        let pixel_size = PixelSize::new(create_info.width, create_info.height);

        Self {
            use_scaled_drawing: create_info.use_scaled_drawing,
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
    /// standalone offscreen render targets that have no window render session).
    pub(crate) fn with_flush_on_frame_end(mut self, flush: bool) -> Self {
        self.flush_on_frame_end = flush;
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
    pub fn create_non_affined_snapshot(&self) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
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
        let context = context
            .as_any_mut()
            .downcast_mut::<DrawingContextImpl>()
            .unwrap_or_else(|| panic!("The layer can only be blitted onto a drawing context of the Skia backend"));
        let gr_context = context.gr_context().cloned();
        let canvas = context.canvas();

        if self.surface.can_blit() {
            self.surface.blit(canvas);
        } else {
            // Drawing a surface draws its snapshot. The snapshot of an
            // in-memory layer is a raster image, which the canvas of a GPU
            // context may draw in another form only.
            let image = drawable_image(gr_context.as_deref(), self.snapshot_image(), false);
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
        let gr_context = context.gr_context().cloned();
        let canvas = context.canvas();
        let size = self.pixel_size();
        if !covers(canvas, (size.width, size.height)) {
            return false;
        }
        if self.surface.can_blit() {
            return self.surface.blit_replacing(canvas);
        }
        let image = drawable_image(gr_context.as_deref(), self.snapshot_image(), false);
        let mut paint = Paint::default();
        paint.set_blend_mode(skia_safe::BlendMode::Src);
        let old_matrix = canvas.local_to_device();
        canvas.reset_matrix();
        canvas.draw_image_with_sampling_options(image, (0.0, 0.0), SamplingOptions::default(), Some(&paint));
        canvas.set_matrix(&old_matrix);
        true
    }

    fn set_frame_dirty_rows(&self, rows: Option<(i32, i32)>) {
        self.surface.set_frame_dirty_rows(rows);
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

    fn create_shared_snapshot(&self) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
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
        Box::new(DrawingContextImpl::with_frame_end(create_info, Vec::new(), Some(frame_end)))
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
