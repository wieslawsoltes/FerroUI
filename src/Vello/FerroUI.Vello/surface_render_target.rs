use crate::drawing_context_impl::{CreateInfo, DrawingContextImpl, VelloBackdrop};
use crate::helpers::image_saving_helper;
use crate::helpers::pixel_format_helper::{scene_size, to_shared_image};
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::immutable_bitmap::ImmutableBitmap;
use crate::scene::{create_scene_sink, IVelloSceneSink, VelloSceneBrush, VelloSceneImage, VelloScenePixelRect};
use crate::vello_options::VelloRenderingMode;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, RenderTargetProperties};
use ferroui_rendering_contracts::{PixelSize, Vector};
use peniko::{BlendMode, Extend, ImageData, ImageQuality};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::rc::Rc;

/// Create info of a [`SurfaceRenderTarget`].
#[derive(Clone, Default)]
pub struct SurfaceRenderTargetCreateInfo {
    /// Width of a render target.
    pub width: i32,

    /// Height of a render target.
    pub height: i32,

    /// Dpi used when rendering to a surface.
    pub dpi: Vector,

    /// The rendering modes in the order they are tried.
    pub rendering_modes: Vec<VelloRenderingMode>,

    /// Apply the DPI as a hidden transform when drawing.
    pub use_scaled_drawing: bool,
}

/// The pixels of a surface in memory: premultiplied RGBA without padding.
struct SurfacePixels {
    /// `None` once the surface is disposed. Shared with the image of the
    /// pixels while one is held: the pixels are copied only when they are
    /// drawn into while an image of them is still in use.
    data: Option<std::sync::Arc<Vec<u8>>>,
    /// Whether anything was drawn: a surface nothing was drawn to has no
    /// backdrop for the next scene.
    has_content: bool,
    /// The pixels as an image, until they change.
    image: Option<ImageData>,
    /// The rectangle around the pixels the scenes rendered since
    /// [`SurfaceRenderTarget::take_changed`] was last asked, `None` for
    /// none of them; [`SurfaceChange::All`] once a scene may have changed
    /// any of them.
    changed: Option<SurfaceChange>,
    /// Recycled scene sink reused across frames to avoid reallocating the
    /// sink's wide-tile grid and persistent offscreen GPU pixel target.
    sink: Option<Box<dyn IVelloSceneSink>>,
}

/// What scenes changed of the pixels of a surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceChange {
    /// Any of them.
    All,
    /// Those of a rectangle.
    Rect(VelloScenePixelRect),
    /// Those of several disjoint rectangles.
    Rects(Vec<VelloScenePixelRect>),
}

impl SurfaceChange {
    fn union(self, other: SurfaceChange) -> SurfaceChange {
        match (self, other) {
            (SurfaceChange::All, _) | (_, SurfaceChange::All) => SurfaceChange::All,
            (SurfaceChange::Rect(a), SurfaceChange::Rect(b)) => {
                if a == b {
                    SurfaceChange::Rect(a)
                } else {
                    SurfaceChange::Rects(vec![a, b])
                }
            }
            (SurfaceChange::Rects(mut a), SurfaceChange::Rect(b)) => {
                if !a.contains(&b) {
                    a.push(b);
                }
                SurfaceChange::Rects(a)
            }
            (SurfaceChange::Rect(a), SurfaceChange::Rects(mut b)) => {
                if !b.contains(&a) {
                    b.push(a);
                }
                SurfaceChange::Rects(b)
            }
            (SurfaceChange::Rects(mut a), SurfaceChange::Rects(b)) => {
                for rect in b {
                    if !a.contains(&rect) {
                        a.push(rect);
                    }
                }
                SurfaceChange::Rects(a)
            }
        }
    }
}

/// Vello render target that writes to a surface in memory: a layer.
///
/// A scene is rendered into the pixels of the surface in whatever rendering
/// mode draws it; a layer that stays on the GPU is part of the GPU modes
/// (design document, stages 7 and 8).
pub struct SurfaceRenderTarget {
    use_scaled_drawing: bool,
    use_opacity_save_layer: Option<bool>,
    pixels: Rc<RefCell<SurfacePixels>>,
    rendering_modes: Vec<VelloRenderingMode>,
    dpi: Vector,
    pixel_size: PixelSize,
    version: Rc<Cell<i32>>,
}

impl SurfaceRenderTarget {
    /// Creates a surface render target. A surface is at least one pixel in
    /// each direction.
    ///
    /// # Panics
    /// Panics when the surface is larger than a scene can be.
    pub fn new(create_info: SurfaceRenderTargetCreateInfo) -> Self {
        let pixel_size = PixelSize::new(create_info.width.max(1), create_info.height.max(1));
        let (width, height) = scene_size(pixel_size);
        crate::perf::count(crate::perf::Phase::SurfaceInMemory, u64::from(width) * u64::from(height) * 4);

        Self {
            use_scaled_drawing: create_info.use_scaled_drawing,
            use_opacity_save_layer: None,
            pixels: Rc::new(RefCell::new(SurfacePixels {
                data: Some(std::sync::Arc::new(vec![0u8; width as usize * height as usize * 4])),
                has_content: false,
                image: None,
                changed: None,
                sink: None,
            })),
            rendering_modes: create_info.rendering_modes,
            dpi: create_info.dpi,
            pixel_size,
            version: Rc::new(Cell::new(1)),
        }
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

    /// Whether the render target lives on a GPU context and can only be used
    /// with it. Never the case for pixels in memory.
    pub fn has_render_context_affinity(&self) -> bool {
        false
    }

    fn image_of(pixels: &mut SurfacePixels, pixel_size: PixelSize) -> Option<ImageData> {
        if pixels.image.is_none() {
            pixels.image = Some(to_shared_image(pixels.data.as_ref()?.clone(), pixel_size));
        }
        pixels.image.clone()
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
        let image = self.image().ok_or_else(|| io::Error::other("SurfaceRenderTarget has been disposed"))?;
        image_saving_helper::save_image(&image, stream, options)
    }

    fn dispose(&self) {
        let mut pixels = self.pixels.borrow_mut();
        pixels.data = None;
        pixels.image = None;
        pixels.sink = None;
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDrawingContextLayerImpl for SurfaceRenderTarget {
    fn blit(&self, context: &mut dyn IDrawingContextImpl) {
        let context = context
            .as_any_mut()
            .downcast_mut::<DrawingContextImpl>()
            .unwrap_or_else(|| panic!("The layer can only be blitted onto a drawing context of the Vello backend"));

        if let Some(image) = self.image() {
            context.draw_image_in_device_space(image, BlendMode::default());
        }
    }

    fn can_blit(&self) -> bool {
        true
    }

    fn is_corrupted(&self) -> bool {
        false
    }

    fn create_shared_snapshot(&self) -> std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl> {
        let image = self.image().unwrap_or_else(|| panic!("SurfaceRenderTarget has been disposed"));
        std::sync::Arc::new(ImmutableBitmap::from_image(image))
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        Box::new(self.create_drawing_context_with(Vec::new()))
    }
}

impl SurfaceRenderTarget {
    /// Replaces the pixels of the surface with what `write` writes into
    /// them (premultiplied RGBA, `width * 4` bytes a row): the surface has
    /// content from then on.
    pub fn write_pixels(&self, write: &mut dyn FnMut(&mut [u8])) {
        let mut pixels = self.pixels.borrow_mut();
        pixels.image = None;
        pixels.sink = None;
        if let Some(data) = pixels.data.as_mut() {
            write(&mut std::sync::Arc::make_mut(data)[..]);
            pixels.has_content = true;
            pixels.changed = Some(SurfaceChange::All);
        }
    }

    /// What the scenes rendered since this was last asked changed of the
    /// pixels, `None` for nothing.
    pub fn take_changed(&self) -> Option<SurfaceChange> {
        self.pixels.borrow_mut().changed.take()
    }

    /// Whether a scene was rendered into the surface.
    pub fn has_content(&self) -> bool {
        self.pixels.borrow().has_content
    }

    /// Creates a drawing context that draws into the surface. `disposables`
    /// run in order when the context is disposed, after the scene was
    /// rendered into the pixels.
    pub fn create_drawing_context_with(&self, disposables: Vec<Box<dyn FnOnce()>>) -> DrawingContextImpl {
        let (width, height) = scene_size(self.pixel_size);
        let sink = match self.pixels.borrow_mut().sink.take() {
            Some(mut sink) if sink.width() == width && sink.height() == height => {
                sink.reset();
                sink
            }
            _ => create_scene_sink(&self.rendering_modes, width, height),
        };

        // What the surface holds stays under the scene. The CPU sink
        // composes over the pixels it is given; a recycled Hybrid sink keeps
        // its previous frame in `pixel_target` on the GPU; other device sinks
        // receive the pixels as an image.
        let backdrop = self.pixels.borrow().has_content.then(|| {
            let (pixels, pixel_size) = (self.pixels.clone(), self.pixel_size);
            VelloBackdrop {
                composes_over_target: sink.retained_pixel_target_size() == Some((u32::from(width), u32::from(height))),
                brush: Box::new(move || {
                    Self::image_of(&mut pixels.borrow_mut(), pixel_size).map(|image| {
                        VelloSceneBrush::Image(VelloSceneImage {
                            image,
                            x_extend: Extend::Pad,
                            y_extend: Extend::Pad,
                            quality: ImageQuality::Low,
                            alpha: 1.0,
                        })
                    })
                }),
            }
        });

        let pixels = self.pixels.clone();
        let create_info = CreateInfo {
            sink,
            backdrop,
            on_finished: Box::new(move |sink| {
                let mut pixels = pixels.borrow_mut();
                pixels.image = None;
                pixels.has_content = true;
                if let Some(data) = pixels.data.as_mut() {
                    // The pixels are this surface's alone again unless an
                    // image of them is still drawn somewhere (the scene
                    // that is rendered may paint with it): then they are
                    // copied here.
                    if std::sync::Arc::strong_count(data) > 1 {
                        crate::perf::count(crate::perf::Phase::PixelCopy, data.len() as u64);
                    }
                    sink.render_to_pixels(&mut std::sync::Arc::make_mut(data)[..]);
                    let change = match sink.rendered_rects() {
                        Some(rects) if rects.len() == 1 => SurfaceChange::Rect(rects[0]),
                        Some(rects) => SurfaceChange::Rects(rects.to_vec()),
                        None => sink.rendered_rect().map_or(SurfaceChange::All, SurfaceChange::Rect),
                    };
                    pixels.changed = Some(match pixels.changed.take() {
                        Some(changed) => changed.union(change),
                        None => change,
                    });
                }
            }),
            scale_drawing_to_dpi: self.use_scaled_drawing,
            dpi: self.dpi,
            rendering_modes: self.rendering_modes.clone(),
        };

        let recycle_pixels = self.pixels.clone();
        let version = self.version.clone();
        let mut all: Vec<Box<dyn FnOnce()>> = vec![Box::new(move || version.set(version.get() + 1))];
        all.extend(disposables);
        DrawingContextImpl::new_with_opacity_save_layer(create_info, all, self.use_opacity_save_layer)
            .with_sink_recycler(Box::new(move |sink| {
            // Only keep non-CPU sinks (e.g. Hybrid GPU sinks that retain an
            // offscreen `pixel_target` across frames). `VelloCpuSceneSink`
            // already pools its `RenderContext` (with worker pool) and warm
            // `Resources` globally via `RendererPool`; holding it per-surface
            // pins extra tile grids/thread pools and blocks cache sharing.
            if sink.rendering_mode() != VelloRenderingMode::Cpu {
                let mut pixels = recycle_pixels.borrow_mut();
                if pixels.data.is_some() {
                    pixels.sink = Some(sink);
                }
            }
        }))
    }
}

impl IDrawableBitmapImpl for SurfaceRenderTarget {
    fn image(&self) -> Option<ImageData> {
        Self::image_of(&mut self.pixels.borrow_mut(), self.pixel_size)
    }
}
