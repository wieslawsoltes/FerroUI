//! Offscreen rendering with a real Metal device through Graphite.
//!
//! The tests talk to Metal through the Objective-C runtime directly; they
//! are skipped (with a note on stderr) on machines without a Metal device.

use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_metal::{
    IMetalDevice, IMetalPlatformSurface, IMetalPlatformSurfaceRenderTarget, IMetalPlatformSurfaceRenderingSession,
};
use ferroui_skia_core::{
    DrawingContextImpl, ImmutableBitmap, PlatformRenderInterface, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo,
    WriteableBitmapImpl,
};
use ferroui_base::logging::{ILogSink, LogEventLevel, Logger};
use ferroui_base::media::immutable::{
    ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush, ImmutablePen, ImmutableSolidColorBrush,
};
use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_base::media::{
    AcrylicBackgroundSource, AlignmentX, AlignmentY, BoxShadows, Color, Colors, EdgeMode, GradientSpreadMethod,
    IExperimentalAcrylicMaterial, IImmutableBrush, RenderOptions, Stretch, TileMode,
};
use ferroui_base::platform::surfaces::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IDrawingContextWithAcrylicLikeSupport,
    IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterface, IPlatformRenderInterfaceContext,
    IReadableBitmapImpl, IRenderTarget, PixelFormat, RenderTargetSceneInfo,
};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::rendering::composition::CompositionTransparencyLevel;
use ferroui_base::{PixelSize, Rect, RelativePoint, RelativeUnit, RoundedRect, Vector};
use skia_safe::gpu::graphite::mtl::backend_textures;
use skia_safe::gpu::graphite::surfaces;
use skia_safe::ColorType;
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::rc::{Rc, Weak};

type Id = *mut c_void;
type Sel = *mut c_void;

#[link(name = "Metal", kind = "framework")]
extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}

#[link(name = "objc")]
extern "C" {
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_msgSend();
}

fn sel(name: &'static [u8]) -> Sel {
    assert!(name.ends_with(b"\0"));
    // SAFETY: `name` is a NUL-terminated string.
    unsafe { sel_registerName(name.as_ptr() as *const c_char) }
}

/// `[object selector]` returning an object.
///
/// # Safety
/// `object` must be a valid object responding to the zero-argument selector.
unsafe fn send(object: Id, selector: Sel) -> Id {
    // SAFETY: `objc_msgSend` is called through a pointer of the method's
    // actual C signature, as the Objective-C ABI requires.
    let f: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    unsafe { f(object, selector) }
}

/// Creates a BGRA8 render target texture.
///
/// # Safety
/// `device` must be a valid `id<MTLDevice>`.
unsafe fn create_texture(device: Id, width: usize, height: usize) -> Id {
    const MTL_PIXEL_FORMAT_BGRA8_UNORM: usize = 80;
    const MTL_TEXTURE_USAGE_SHADER_READ_AND_RENDER_TARGET: usize = 0x1 | 0x4;

    // SAFETY: the selectors exist on the receivers with exactly these
    // signatures (NSUInteger is `usize`, BOOL is `bool` on arm64 and `i8`
    // compatible on x86_64 for the values used).
    unsafe {
        let class = objc_getClass(b"MTLTextureDescriptor\0".as_ptr() as *const c_char);
        let make: unsafe extern "C" fn(Id, Sel, usize, usize, usize, bool) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let descriptor = make(
            class,
            sel(b"texture2DDescriptorWithPixelFormat:width:height:mipmapped:\0"),
            MTL_PIXEL_FORMAT_BGRA8_UNORM,
            width,
            height,
            false,
        );

        let set_usage: unsafe extern "C" fn(Id, Sel, usize) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        set_usage(descriptor, sel(b"setUsage:\0"), MTL_TEXTURE_USAGE_SHADER_READ_AND_RENDER_TARGET);

        let new_texture: unsafe extern "C" fn(Id, Sel, Id) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        new_texture(device, sel(b"newTextureWithDescriptor:\0"), descriptor)
    }
}

/// A Metal device and command queue owned by the test.
struct TestMetalDevice {
    weak_self: Weak<TestMetalDevice>,
    device: Id,
    queue: Id,
}

impl TestMetalDevice {
    fn try_new() -> Option<Rc<Self>> {
        // SAFETY: plain framework call; returns nil when there is no device.
        let device = unsafe { MTLCreateSystemDefaultDevice() };
        if device.is_null() {
            return None;
        }

        // SAFETY: `device` is a valid `id<MTLDevice>`.
        let queue = unsafe { send(device, sel(b"newCommandQueue\0")) };
        if queue.is_null() {
            // SAFETY: balances the +1 of the creation.
            unsafe { send(device, sel(b"release\0")) };
            return None;
        }

        Some(Rc::new_cyclic(|weak_self| Self { weak_self: weak_self.clone(), device, queue }))
    }
}

impl Drop for TestMetalDevice {
    fn drop(&mut self) {
        // SAFETY: balances the +1 references taken in `try_new`.
        unsafe {
            send(self.queue, sel(b"release\0"));
            send(self.device, sel(b"release\0"));
        }
    }
}

impl IOptionalFeatureProvider for TestMetalDevice {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IMetalDevice>() {
            let device: Rc<dyn IMetalDevice> = self.weak_self.upgrade()?;
            return Some(Rc::new(device));
        }
        None
    }
}

impl IPlatformGraphicsContext for TestMetalDevice {
    fn is_lost(&self) -> bool {
        false
    }
    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
    fn dispose(&self) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IMetalDevice for TestMetalDevice {
    fn device(&self) -> *mut c_void {
        self.device
    }
    fn command_queue(&self) -> *mut c_void {
        self.queue
    }
}

fn red() -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::new(Colors::RED)
}

fn aliased() -> RenderOptions {
    RenderOptions { edge_mode: EdgeMode::Aliased, ..RenderOptions::default() }
}

fn pixel(bitmap: &ImmutableBitmap, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let image = bitmap.image();
    let pixmap = image.peek_pixels().expect("the bitmap is a raster image");
    let color = pixmap.get_color((x, y));
    (color.r(), color.g(), color.b(), color.a())
}

#[test]
fn graphite_offscreen_render_target_draws_and_reads_back() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    crate::register_factories();
    let render_interface = PlatformRenderInterface::default();
    let context = render_interface.create_backend_context(Some(device.clone()));
    assert!(!context.is_lost());

    let layer = context.create_offscreen_render_target(PixelSize::new(64, 64), Vector::new(1.0, 1.0), true);
    let mut drawing_context = layer.create_drawing_context();
    drawing_context.clear(Colors::WHITE);
    drawing_context.push_render_options(aliased());
    drawing_context.draw_rectangle(
        Some(&red()),
        None,
        RoundedRect::from_rect(Rect::new(8.0, 8.0, 16.0, 16.0)),
        &BoxShadows::default(),
    );
    drawing_context.pop_render_options();

    let gradient = ImmutableLinearGradientBrush::new(
        &[ImmutableGradientStop::new(0.0, Colors::BLUE), ImmutableGradientStop::new(1.0, Colors::LIME)],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.0, RelativeUnit::Relative)),
        None,
    );
    drawing_context.draw_rectangle(
        Some(&gradient),
        None,
        RoundedRect::from_radius(Rect::new(0.0, 32.0, 64.0, 32.0), 8.0),
        &BoxShadows::default(),
    );

    // A layer of the GPU context, blitted back.
    let inner = drawing_context.create_layer(PixelSize::new(64, 64));
    let mut inner_context = inner.create_drawing_context();
    inner_context.push_render_options(aliased());
    inner_context.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::BLACK)),
        None,
        RoundedRect::from_rect(Rect::new(40.0, 8.0, 16.0, 16.0)),
        &BoxShadows::default(),
    );
    inner_context.pop_render_options();
    inner_context.dispose();
    inner.blit(&mut *drawing_context);
    inner.dispose();

    drawing_context.dispose();

    let surface_render_target = layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap();
    assert!(surface_render_target.has_render_context_affinity());

    let snapshot = surface_render_target.create_non_affined_snapshot();
    let snapshot = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    assert_eq!(PixelSize::new(64, 64), snapshot.pixel_size());

    assert_eq!((255, 255, 255, 255), pixel(snapshot, 2, 2));
    assert_eq!((255, 0, 0, 255), pixel(snapshot, 16, 16));
    assert_eq!((255, 255, 255, 255), pixel(snapshot, 30, 16));
    assert_eq!((0, 0, 0, 255), pixel(snapshot, 48, 16));

    let (r, g, b, _) = pixel(snapshot, 1, 48);
    assert!(b > 235 && g < 20 && r < 20, "gradient start: {:?}", pixel(snapshot, 1, 48));
    let (r, g, b, _) = pixel(snapshot, 62, 48);
    assert!(g > 235 && b < 20 && r < 20, "gradient end: {:?}", pixel(snapshot, 62, 48));
    // The rounded corner of the gradient rectangle shows the background.
    assert_eq!((255, 255, 255, 255), pixel(snapshot, 0, 63));

    // The same contents can be encoded.
    let mut encoded = Vec::new();
    surface_render_target.save(&mut encoded, &BitmapEncoderOptions::Png(Default::default())).unwrap();
    let decoded = ImmutableBitmap::from_stream(&mut encoded.as_slice()).unwrap();
    assert_eq!((255, 0, 0, 255), pixel(&decoded, 16, 16));

    layer.dispose();
    context.dispose();
}

/// A Metal surface that renders to a texture owned by the test.
///
/// A surface is shared between the threads: the texture is kept as the
/// value of its handle, and the count of presentations and the waits are atomic.
#[derive(Clone)]
struct TextureSurface {
    texture: usize,
    size: PixelSize,
    presented: std::sync::Arc<std::sync::atomic::AtomicU32>,
    waits: Waits,
}

impl IPlatformRenderSurface for TextureSurface {
    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IMetalPlatformSurface>() {
            // The view is a handle of the calling thread to the same surface.
            let surface: Rc<dyn IMetalPlatformSurface> = Rc::new(self.clone());
            return Some(Rc::new(surface));
        }
        None
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IMetalPlatformSurface for TextureSurface {
    fn create_metal_render_target(&self, _device: Rc<dyn IMetalDevice>) -> Rc<dyn IMetalPlatformSurfaceRenderTarget> {
        Rc::new(TextureRenderTarget {
            texture: self.texture as Id,
            size: self.size,
            presented: self.presented.clone(),
            waits: self.waits.clone(),
        })
    }
}

/// How many microseconds the window waits when it is asked for the texture of a frame, and when it takes the frame.
#[derive(Clone, Default)]
struct Waits(std::sync::Arc<[std::sync::atomic::AtomicU64; 2]>);

impl Waits {
    fn wait(&self, place: usize) {
        let micros = self.0[place].load(std::sync::atomic::Ordering::SeqCst);
        if micros != 0 {
            std::thread::sleep(std::time::Duration::from_micros(micros));
        }
    }
}

struct TextureRenderTarget {
    texture: Id,
    size: PixelSize,
    presented: std::sync::Arc<std::sync::atomic::AtomicU32>,
    waits: Waits,
}

impl IPlatformRenderSurfaceRenderTarget for TextureRenderTarget {}

impl IMetalPlatformSurfaceRenderTarget for TextureRenderTarget {
    fn begin_rendering(&self) -> Rc<dyn IMetalPlatformSurfaceRenderingSession> {
        self.waits.wait(0);
        Rc::new(TextureSession {
            texture: self.texture,
            size: self.size,
            presented: self.presented.clone(),
            waits: self.waits.clone(),
        })
    }
    fn dispose(&self) {}
}

struct TextureSession {
    texture: Id,
    size: PixelSize,
    presented: std::sync::Arc<std::sync::atomic::AtomicU32>,
    waits: Waits,
}

impl IMetalPlatformSurfaceRenderingSession for TextureSession {
    fn texture(&self) -> *mut c_void {
        self.texture
    }
    fn size(&self) -> PixelSize {
        self.size
    }
    fn scaling(&self) -> f64 {
        2.0
    }
    fn is_y_flipped(&self) -> bool {
        false
    }
    fn dispose(&self) {
        self.waits.wait(1);
        self.presented.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn graphite_renders_to_a_metal_surface_texture() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    let size = PixelSize::new(32, 32);
    // SAFETY: the device handle is valid for the lifetime of `device`.
    let texture = unsafe { create_texture(device.device, 32, 32) };
    assert!(!texture.is_null());

    let presented = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let surface: std::sync::Arc<dyn IPlatformRenderSurface> =
        std::sync::Arc::new(TextureSurface { texture: texture as usize, size, presented: presented.clone(), waits: Waits::default() });

    let gpu = super::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let context = ferroui_skia_core::SkiaContext::new(Some(gpu));

    assert!(context.is_ready_to_create_render_target(std::slice::from_ref(&surface)));
    let render_target = context.create_render_target(std::slice::from_ref(&surface));

    let scene_info = RenderTargetSceneInfo::new(size, 2.0, CompositionTransparencyLevel::None);
    let (mut drawing_context, _) = render_target.create_drawing_context(&scene_info);
    drawing_context.clear(Colors::BLUE);
    drawing_context.push_render_options(aliased());
    drawing_context.draw_rectangle(
        Some(&red()),
        None,
        RoundedRect::from_rect(Rect::new(0.0, 0.0, 16.0, 16.0)),
        &BoxShadows::default(),
    );
    drawing_context.pop_render_options();
    assert_eq!(0, presented.load(std::sync::atomic::Ordering::SeqCst));
    drawing_context.dispose();

    // Disposing the drawing context flushes to the GPU and ends the session.
    assert_eq!(1, presented.load(std::sync::atomic::Ordering::SeqCst));

    // Read the texture back through a second surface over it.
    // SAFETY: `texture` is alive until it is released below.
    let backend_texture = unsafe { backend_textures::make_metal((32, 32), texture) };
    let mut readback = gr_context
        .with_recorder(|recorder| {
            surfaces::wrap_backend_texture(recorder, &backend_texture, ColorType::BGRA8888, None, None)
        })
        .expect("the texture can be wrapped");
    let image = gr_context.snapshot_to_raster(&mut readback).expect("the texture can be read back");
    let snapshot = ImmutableBitmap::from_image(image.clone(), None);
    let pixmap = image.peek_pixels().unwrap();
    let color = |x: i32, y: i32| pixmap.get_color((x, y));

    assert_eq!(skia_safe::Color::RED, color(8, 8));
    assert_eq!(skia_safe::Color::BLUE, color(24, 8));
    assert_eq!(skia_safe::Color::BLUE, color(8, 24));
    assert_eq!(PixelSize::new(32, 32), snapshot.pixel_size());

    drop(readback);
    render_target.dispose();
    context.dispose();
    drop(gr_context);

    // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no longer
    // references the texture.
    unsafe { send(texture, sel(b"release\0")) };
}

// ---------------------------------------------------------------------------
// Raster images through Graphite
// ---------------------------------------------------------------------------

fn no_interpolation() -> RenderOptions {
    RenderOptions {
        edge_mode: EdgeMode::Aliased,
        bitmap_interpolation_mode: BitmapInterpolationMode::None,
        ..RenderOptions::default()
    }
}

/// A 4x4 bitmap: the left half red, the right half blue.
fn two_tone_bitmap() -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
    let mut data = Vec::new();
    for _ in 0..4 {
        for x in 0..4 {
            // BGRA, premultiplied.
            data.extend_from_slice(if x < 2 { &[0u8, 0, 255, 255] } else { &[255u8, 0, 0, 255] });
        }
    }

    std::sync::Arc::new(
        ImmutableBitmap::from_pixels(
            PixelSize::new(4, 4),
            Vector::new(96.0, 96.0),
            16,
            PixelFormat::BGRA8888,
            AlphaFormat::Premul,
            &data,
        )
        .unwrap(),
    )
}

/// Fills a 4x4 writeable bitmap with a BGRA color.
fn fill_writeable_bitmap(bitmap: &WriteableBitmapImpl, bgra: [u8; 4]) {
    let framebuffer = bitmap.lock();
    framebuffer.with_data(&mut |pixels| {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&bgra);
        }
    });
    framebuffer.dispose();
}

/// A Graphite context on the Metal device of the test, and an offscreen
/// render target of it.
struct GraphiteTarget {
    gr_context: Rc<crate::graphite::GraphiteGrContext>,
    context: ferroui_skia_core::SkiaContext,
    layer: Rc<dyn IDrawingContextLayerImpl>,
}

impl GraphiteTarget {
    fn new(device: &Rc<TestMetalDevice>) -> Self {
        Self::with_side(device, 64, 1.0)
    }

    /// A render target of `side` by `side` pixels at `scaling` (its DPI; the
    /// drawing is not scaled to it, a test sets the transform).
    fn with_side(device: &Rc<TestMetalDevice>, side: i32, scaling: f64) -> Self {
        Self::of(super::SkiaMetalGpu::new(device.clone(), None, None), side, scaling)
    }

    fn of(gpu: Rc<super::SkiaMetalGpu>, side: i32, scaling: f64) -> Self {
        let gr_context = gpu.gr_context();
        let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
        let layer = context.create_offscreen_render_target(PixelSize::new(side, side), Vector::new(scaling, scaling), true);
        Self { gr_context, context, layer }
    }

    /// Draws onto the render target, without interpolation and aliased.
    fn draw(&self, draw: impl FnOnce(&mut dyn IDrawingContextImpl)) {
        let mut drawing_context = self.layer.create_drawing_context();
        drawing_context.push_render_options(no_interpolation());
        draw(&mut *drawing_context);
        drawing_context.pop_render_options();
        drawing_context.dispose();
    }

    /// Reads the render target back from the GPU.
    fn snapshot(&self) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
        self.layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap().create_non_affined_snapshot()
    }

    fn pixel(&self, x: i32, y: i32) -> (u8, u8, u8, u8) {
        let snapshot = self.snapshot();
        pixel(snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap(), x, y)
    }

    fn dispose(self) {
        self.layer.dispose();
        self.context.dispose();
    }
}

const WHITE: (u8, u8, u8, u8) = (255, 255, 255, 255);
const RED: (u8, u8, u8, u8) = (255, 0, 0, 255);
const BLUE: (u8, u8, u8, u8) = (0, 0, 255, 255);
const LIME: (u8, u8, u8, u8) = (0, 255, 0, 255);

/// A thread that knows nothing but the device makes the context while this one asks for it, with the pipelines of the records; what is drawn with
/// it here is what one made here draws. Whoever has another device or queue leaves it there.
#[cfg(feature = "language-binding")]
#[test]
fn a_context_made_ahead_on_another_thread_draws_the_window_of_its_device() {
    use super::context_ahead::{take_from, MetalContextAhead};
    use ferroui_base::utilities::MadeAhead;

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let place = &*Box::leak(Box::new(MadeAhead::new()));
    let ahead = MetalContextAhead::ask_for(place).expect("nobody asked before");
    assert!(MetalContextAhead::ask_for(place).is_none(), "it is made once");
    let (at, queue) = (device.device as usize, device.queue as usize);
    // SAFETY: both live as long as the test, which waits for the thread.
    let maker = std::thread::spawn(move || unsafe { ahead.make(at as *mut c_void, queue as *mut c_void) });
    assert!(take_from(place, device.device, std::ptr::null_mut()).is_none(), "the context of another queue");
    let context = take_from(place, device.device, device.queue).expect("the context made ahead");
    assert!(take_from(place, device.device, device.queue).is_none(), "it is given once");
    maker.join().expect("the thread ends");

    let gpu_budget = crate::graphite::default_graphite_gpu_budget(None);
    let target = GraphiteTarget::of(super::SkiaMetalGpu::with_context(device.clone(), context, gpu_budget), 64, 1.0);
    let bitmap = two_tone_bitmap();
    target.draw(|context| {
        context.clear(Colors::WHITE);
        context.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 4.0, 4.0), Rect::new(8.0, 8.0, 16.0, 16.0));
    });
    assert_eq!([WHITE, RED, BLUE], [target.pixel(2, 2), target.pixel(12, 16), target.pixel(20, 16)]);
    target.dispose();
}

#[test]
fn graphite_draws_raster_bitmaps() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);

    let immutable = two_tone_bitmap();
    let writeable = WriteableBitmapImpl::new(
        PixelSize::new(4, 4),
        Vector::new(96.0, 96.0),
        PixelFormat::BGRA8888,
        AlphaFormat::Premul,
    );
    fill_writeable_bitmap(&writeable, [0, 255, 0, 255]);

    let source = Rect::new(0.0, 0.0, 4.0, 4.0);
    assert_eq!(0, target.gr_context.uploaded_image_count());
    target.draw(|context| {
        context.clear(Colors::WHITE);
        context.draw_bitmap(&*immutable, 1.0, source, Rect::new(8.0, 8.0, 16.0, 16.0));
        context.draw_bitmap(&*writeable, 1.0, source, Rect::new(40.0, 8.0, 16.0, 16.0));
        // A part of the bitmap, and the bitmap a second time: its texture is
        // uploaded once.
        context.draw_bitmap(&*immutable, 1.0, Rect::new(2.0, 0.0, 2.0, 4.0), Rect::new(8.0, 40.0, 16.0, 16.0));
    });
    assert_eq!(2, target.gr_context.uploaded_image_count());

    assert_eq!(WHITE, target.pixel(2, 2));
    assert_eq!(RED, target.pixel(12, 16));
    assert_eq!(BLUE, target.pixel(20, 16));
    assert_eq!(WHITE, target.pixel(30, 16));
    assert_eq!(LIME, target.pixel(48, 16));
    assert_eq!(BLUE, target.pixel(12, 48));
    assert_eq!(BLUE, target.pixel(20, 48));
    assert_eq!(WHITE, target.pixel(30, 48));

    // The textures live as long as the images they were made from: reading
    // back flushed the context, and both images are still held.
    assert_eq!(2, target.gr_context.uploaded_image_count());

    // New pixels of the writeable bitmap are a new image: it is uploaded
    // when it is drawn, and the texture of the old pixels goes with the next
    // flush.
    fill_writeable_bitmap(&writeable, [255, 0, 0, 255]);
    target.draw(|context| {
        context.draw_bitmap(&*writeable, 1.0, source, Rect::new(40.0, 40.0, 16.0, 16.0));
    });
    assert_eq!(BLUE, target.pixel(48, 48));
    assert_eq!(LIME, target.pixel(48, 16));
    assert_eq!(2, target.gr_context.uploaded_image_count());

    // A disposed bitmap releases its texture with the next flush.
    immutable.dispose();
    IBitmapImpl::dispose(&*writeable);
    target.gr_context.flush();
    assert_eq!(0, target.gr_context.uploaded_image_count());

    target.dispose();
}

#[test]
fn graphite_drops_a_released_texture_within_the_sweep_interval_when_nothing_is_uploaded() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let immutable = two_tone_bitmap();
    let source = Rect::new(0.0, 0.0, 4.0, 4.0);
    target.draw(|context| context.draw_bitmap(&*immutable, 1.0, source, Rect::new(8.0, 8.0, 16.0, 16.0)));
    assert_eq!(1, target.gr_context.uploaded_image_count());
    // Long enough without an upload that the flushes walk the images only every interval.
    let interval = crate::graphite::UPLOADED_IMAGE_SWEEP_INTERVAL;
    for _ in 0..=interval {
        target.gr_context.flush();
    }
    assert_eq!(1, target.gr_context.uploaded_image_count(), "the image is still held");
    immutable.dispose();
    let mut flushes = 0;
    while target.gr_context.uploaded_image_count() != 0 {
        target.gr_context.flush();
        flushes += 1;
        assert!(flushes <= interval, "the texture is not released within {interval} flushes");
    }
    target.dispose();
}

/// 200 pictures, each of another size, so that hardly one takes the texture of another: the caches stay
/// under their budget while the pictures come, and give the memory back when they end.
#[test]
fn pictures_of_changing_size_stay_under_the_budget_of_the_caches() {
    const BUDGET: i64 = 8 * 1024 * 1024;
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    target.gr_context.set_resource_cache_limit(BUDGET);
    let flush = || {
        target.gr_context.flush();
        let context = target.gr_context.shared_context().expect("the context is alive");
        assert!(context.lock().submit_and_wait());
    };
    let mut uploaded = 0;
    let mut most = 0;
    for index in 0..200 {
        let side = 64 + index * 2;
        let picture = picture_of(side, index as u8);
        let source = Rect::new(0.0, 0.0, side as f64, side as f64);
        target.draw(|context| {
            context.draw_bitmap(&*picture, 1.0, source, Rect::new(0.0, 0.0, 64.0, 64.0));
            // The upload made room for itself. (What a finished frame gives back is counted at once, and
            // room for it is made by the next upload: between frames there may be one picture more.)
            let [context, context_budget, recorder, recorder_budget] = target.gr_context.budgets_for_tests();
            assert!(context <= context_budget, "{index}: {context} bytes of {context_budget} in the context");
            assert!(recorder <= recorder_budget, "{index}: {recorder} bytes of {recorder_budget} in the recorder");
            most = most.max(recorder);
        });
        flush();
        picture.dispose();
        uploaded += i64::from(side * side * 4);
    }
    assert!(uploaded > 7 * BUDGET, "the pictures are many times the budget: {uploaded} bytes");

    (0..12).for_each(|_| flush());
    let [_, _, recorder, _] = target.gr_context.budgets_for_tests();
    assert!(recorder * 4 < most, "{recorder} bytes stay of the {most} there were while the pictures came");
    target.dispose();
}

const SIDE: i32 = 192;
/// The pixels of `picture(31)`.
const BLUE_31: (u8, u8, u8, u8) = (0, 0, 31, 255);

/// A picture of `SIDE` by `SIDE` pixels of one shade of blue: an image of its own, as each picture of a
/// video is.
fn picture(shade: u8) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
    picture_of(SIDE, shade)
}

fn picture_of(side: i32, shade: u8) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
    let data = [shade, 0, 0, 255].repeat((side * side) as usize);
    let size = PixelSize::new(side, side);
    let dpi = Vector::new(96.0, 96.0);
    std::sync::Arc::new(
        ImmutableBitmap::from_pixels(size, dpi, side * 4, PixelFormat::BGRA8888, AlphaFormat::Premul, &data).unwrap(),
    )
}

#[test]
fn an_image_that_replaces_another_takes_the_texture_and_the_buffer_it_had() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let source = Rect::new(0.0, 0.0, SIDE as f64, SIDE as f64);
    // A frame with a picture of its own, drawn by the GPU to its end: what the frame before left is free.
    let frame = |shade: u8| {
        let picture = picture(shade);
        target.draw(|context| context.draw_bitmap(&*picture, 1.0, source, Rect::new(0.0, 0.0, 64.0, 64.0)));
        target.gr_context.flush();
        picture.dispose();
        let context = target.gr_context.shared_context().expect("the context is alive");
        assert!(context.lock().submit_and_wait());
    };
    let pictures = |work: &device_work::Work| {
        let side = SIDE as usize;
        let buffers = work.buffers.iter().filter(|bytes| **bytes >= side * side * 4).count();
        (work.textures.iter().filter(|size| **size == (side, side)).count(), buffers)
    };
    let first = device_work::count(&device, || frame(1));
    let (textures, buffers) = pictures(&first);
    assert!(textures == 1 && buffers >= 1, "the first picture has a texture and an upload buffer made: {first:?}");

    for shade in 2..12 {
        frame(shade);
    }
    let after = device_work::count(&device, || (12..32).for_each(&frame));
    // None, as long as the pictures come one after the other; a few where the machine halts the test for
    // longer than a texture waits for the next picture.
    let (textures, buffers) = pictures(&after);
    assert!(textures <= 4 && buffers <= 4, "{textures} textures and {buffers} buffers made for 20 pictures: {after:?}");
    println!("20 pictures of one size: {textures} textures and {buffers} upload buffers made");
    assert_eq!(BLUE_31, target.pixel(32, 32), "the last picture is shown");

    // No picture comes any more: the memory of the last ones goes with the flushes after them.
    for _ in 0..12 {
        target.gr_context.flush();
        let context = target.gr_context.shared_context().expect("the context is alive");
        assert!(context.lock().submit_and_wait());
    }
    let anew = device_work::count(&device, || frame(32));
    assert_eq!(1, pictures(&anew).0, "the texture was freed, so the next picture has one made: {anew:?}");
    target.dispose();
}

#[test]
fn graphite_draws_an_in_memory_render_target() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);

    // A render target without a GPU context: its snapshot is a raster image.
    let raster = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
        width: 8,
        height: 8,
        dpi: Vector::new(96.0, 96.0),
        format: None,
        disable_text_lcd_rendering: true,
        text_rendering: Default::default(),
        gr_context: None,
        gpu: None,
        frame_text_rendering: None,
        session: None,
        disable_manual_fbo: true,
        use_scaled_drawing: false,
    });
    assert!(!raster.has_render_context_affinity());
    let fill = |color| {
        let mut raster_context = raster.create_drawing_context();
        raster_context.clear(color);
        raster_context.dispose();
    };
    fill(Colors::LIME);

    target.draw(|context| {
        context.clear(Colors::WHITE);
        context.draw_bitmap(&raster, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(16.0, 16.0, 32.0, 32.0));
    });
    assert_eq!(WHITE, target.pixel(8, 8));
    assert_eq!(LIME, target.pixel(32, 32));
    assert_eq!(1, target.gr_context.uploaded_image_count());

    // Drawing into the render target again makes a new snapshot of it.
    fill(Colors::BLUE);
    target.draw(|context| {
        context.draw_bitmap(&raster, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(16.0, 16.0, 32.0, 32.0));
    });
    assert_eq!(BLUE, target.pixel(32, 32));
    assert_eq!(1, target.gr_context.uploaded_image_count());

    // A layer that cannot blit is drawn as its snapshot: an in-memory layer
    // onto the canvas of the GPU context too.
    fill(Colors::RED);
    target.draw(|context| {
        context.clear(Colors::WHITE);
        raster.blit(context);
    });
    assert_eq!(RED, target.pixel(4, 4));
    assert_eq!(WHITE, target.pixel(12, 12));

    IBitmapImpl::dispose(&raster);
    target.gr_context.flush();
    assert_eq!(0, target.gr_context.uploaded_image_count());
    target.dispose();
}

#[test]
fn graphite_fills_with_an_image_brush() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);

    let bitmap = Rc::new(Bitmap::from_impl(two_tone_bitmap()));
    let brush = ImmutableImageBrush::new(
        Some(bitmap),
        AlignmentX::Center,
        AlignmentY::Center,
        None,
        1.0,
        None,
        RelativePoint::default(),
        None,
        Stretch::Fill,
        TileMode::None,
        None,
    );

    target.draw(|context| {
        context.clear(Colors::WHITE);
        // As a fill.
        context.draw_rectangle(
            Some(&brush),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
            &BoxShadows::default(),
        );
        // As a stroke: the image is laid out over the stroked rectangle.
        let stroke_brush: Rc<dyn IImmutableBrush> = Rc::new(brush.clone());
        let pen = ImmutablePen::with_brush(Some(stroke_brush), 8.0);
        context.draw_rectangle(
            None,
            Some(&pen),
            RoundedRect::from_rect(Rect::new(36.0, 36.0, 24.0, 24.0)),
            &BoxShadows::default(),
        );
    });

    assert_eq!(RED, target.pixel(8, 16));
    assert_eq!(BLUE, target.pixel(24, 16));
    assert_eq!(WHITE, target.pixel(48, 16));
    assert_eq!(RED, target.pixel(36, 48));
    assert_eq!(BLUE, target.pixel(60, 48));
    assert_eq!(WHITE, target.pixel(48, 48));

    target.dispose();
}

#[test]
fn graphite_uploads_encoded_images_and_draws_the_acrylic_noise() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);

    // An image that is decoded on demand has a texture form too, and the
    // form of a texture is the texture itself.
    let encoded = {
        let mut bytes = Vec::new();
        two_tone_bitmap().save(&mut bytes, &BitmapEncoderOptions::Png(Default::default())).unwrap();
        skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&bytes)).unwrap()
    };
    assert!(!encoded.is_texture_backed());
    let texture = target.gr_context.drawable_image(&encoded, false);
    assert!(texture.is_texture_backed());
    assert_ne!(encoded.unique_id(), texture.unique_id());
    assert_eq!(texture.unique_id(), target.gr_context.drawable_image(&encoded, false).unique_id());
    assert_eq!(texture.unique_id(), target.gr_context.drawable_image(&texture, false).unique_id());
    assert_eq!(texture.unique_id(), target.gr_context.drawable_image(&texture, true).unique_id());
    // The form with mipmaps is another texture, made once.
    let mipmapped = target.gr_context.drawable_image(&encoded, true);
    assert!(mipmapped.is_texture_backed() && mipmapped.has_mipmaps());
    assert!(!texture.has_mipmaps());
    assert_eq!(mipmapped.unique_id(), target.gr_context.drawable_image(&encoded, true).unique_id());
    drop(mipmapped);
    assert_eq!(1, target.gr_context.uploaded_image_count());
    drop(encoded);
    target.gr_context.flush();
    assert_eq!(0, target.gr_context.uploaded_image_count());
    drop(texture);

    struct Material;

    impl IExperimentalAcrylicMaterial for Material {
        fn background_source(&self) -> AcrylicBackgroundSource {
            AcrylicBackgroundSource::None
        }
        fn tint_color(&self) -> Color {
            Colors::BLUE
        }
        fn tint_opacity(&self) -> f64 {
            1.0
        }
        fn material_color(&self) -> Color {
            Colors::RED
        }
        fn fallback_color(&self) -> Color {
            Colors::GRAY
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    target.draw(|context| {
        context.clear(Colors::WHITE);
        let context = context.as_any_mut().downcast_mut::<DrawingContextImpl>().unwrap();
        context.draw_rectangle_with_material(&Material, RoundedRect::from_rect(Rect::new(8.0, 8.0, 48.0, 48.0)));
    });

    let snapshot = target.snapshot();
    let snapshot = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    let (r, g, b, a) = pixel(snapshot, 32, 32);
    assert!(a == 255 && b > 240 && r < 12 && g < 12, "tinted blue: {:?}", (r, g, b, a));
    assert_eq!(WHITE, pixel(snapshot, 2, 2));
    // The noise makes the fill slightly uneven.
    let distinct: std::collections::HashSet<_> = (10..54).map(|x| pixel(snapshot, x, 32)).collect();
    assert!(distinct.len() > 1, "the noise texture is applied");

    target.dispose();
}

/// A 64x64 bitmap of vertical stripes four pixels wide, black and white,
/// placed so that the middle of every block of eight columns lies inside a
/// black stripe.
fn striped_bitmap() -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
    let mut data = Vec::new();
    for _ in 0..64 {
        for x in 0..64 {
            let black = (2..6).contains(&(x % 8));
            data.extend_from_slice(if black { &[0u8, 0, 0, 255] } else { &[255u8, 255, 255, 255] });
        }
    }

    std::sync::Arc::new(
        ImmutableBitmap::from_pixels(
            PixelSize::new(64, 64),
            Vector::new(96.0, 96.0),
            256,
            PixelFormat::BGRA8888,
            AlphaFormat::Premul,
            &data,
        )
        .unwrap(),
    )
}

#[test]
fn graphite_downscales_with_mipmaps_like_the_raster_backend() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let bitmap = striped_bitmap();

    let raster = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
        width: 64,
        height: 64,
        dpi: Vector::new(96.0, 96.0),
        format: None,
        disable_text_lcd_rendering: true,
        text_rendering: Default::default(),
        gr_context: None,
        gpu: None,
        frame_text_rendering: None,
        session: None,
        disable_manual_fbo: true,
        use_scaled_drawing: false,
    });

    // The bitmap at an eighth of its size, once per quality.
    let draw = |context: &mut dyn IDrawingContextImpl| {
        context.clear(Colors::WHITE);
        for (mode, y) in [(BitmapInterpolationMode::LowQuality, 0.0), (BitmapInterpolationMode::MediumQuality, 16.0)] {
            context.push_render_options(RenderOptions {
                edge_mode: EdgeMode::Aliased,
                bitmap_interpolation_mode: mode,
                ..RenderOptions::default()
            });
            context.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 64.0, 64.0), Rect::new(0.0, y, 8.0, 8.0));
            context.pop_render_options();
        }
    };
    {
        let mut raster_context = raster.create_drawing_context();
        draw(&mut *raster_context);
        raster_context.dispose();
    }
    let mut drawing_context = target.layer.create_drawing_context();
    draw(&mut *drawing_context);
    drawing_context.dispose();
    drop(drawing_context);

    let expected = raster.snapshot_image();
    let expected = expected.peek_pixels().expect("the snapshot of an in-memory surface is a raster image");
    let expected = |x: i32, y: i32| {
        let color = expected.get_color((x, y));
        (color.r(), color.g(), color.b(), color.a())
    };
    let snapshot = target.snapshot();
    let snapshot = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();

    // Without mipmaps a sample falls inside a black stripe; with them every
    // pixel is the average of a black and a white stripe.
    for x in 0..8 {
        assert!(pixel(snapshot, x, 4).0 < 16, "low quality at {x}: {:?}", pixel(snapshot, x, 4));
        let (actual, raster) = (pixel(snapshot, x, 20), expected(x, 20));
        assert!((100..=156).contains(&raster.0), "the raster backend averages at {x}: {raster:?}");
        for (a, b) in [(actual.0, raster.0), (actual.1, raster.1), (actual.2, raster.2), (actual.3, raster.3)] {
            assert!(a.abs_diff(b) <= 24, "medium quality at {x}: {actual:?}, the raster backend: {raster:?}");
        }
    }
    // One image, uploaded once; the mipmaps were made for the second draw.
    assert_eq!(1, target.gr_context.uploaded_image_count());

    IBitmapImpl::dispose(&raster);
    target.dispose();
}

/// Who draws on a lent canvas gives Skia the images he has, which are no textures: the image itself, a
/// shader of it, a picture with it. The recorder asks the context for the texture of each, which is
/// uploaded once, and gone a few flushes after the image.
#[cfg(feature = "language-binding")]
#[test]
fn a_raster_image_somebody_else_draws_is_a_texture_of_the_context() {
    use skia_safe::{Color, ImageInfo, Paint, Picture, PictureRecorder, SamplingOptions, SurfaceProps};

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let context = &target.gr_context;
    let info = ImageInfo::new_n32_premul((64, 64), None);
    let mut surface = context.create_surface(&info, &SurfaceProps::default()).expect("a surface");
    let of = |color: Color| {
        let mut pixels = skia_safe::Bitmap::new();
        pixels.alloc_n32_pixels((8, 8), false);
        pixels.erase_color(color);
        pixels.set_immutable();
        pixels
    };
    let read = |surface: &mut skia_safe::Surface, at: [(i32, i32); 4]| {
        let image = context.snapshot_to_raster(surface).expect("the pixels of the surface");
        let pixels = image.peek_pixels().expect("a raster image");
        at.map(|at| pixels.get_color(at))
    };

    let red = of(Color::RED);
    let image = red.as_image();
    assert!(!image.is_texture_backed());
    let picture: Picture = {
        let mut recorder = PictureRecorder::new();
        recorder.begin_recording(skia_safe::Rect::from_wh(64.0, 64.0), false).draw_image(&image, (0.0, 32.0), None);
        recorder.finish_recording_as_picture(None).expect("a picture")
    };
    let canvas = surface.canvas();
    canvas.clear(Color::WHITE);
    canvas.draw_image(&image, (0.0, 0.0), None);
    let mut paint = Paint::default();
    paint.set_shader(image.to_shader(None, SamplingOptions::default(), None));
    canvas.draw_rect(skia_safe::Rect::from_xywh(32.0, 0.0, 8.0, 8.0), &paint);
    canvas.draw_picture(&picture, None, None);
    let drawn = read(&mut surface, [(4, 4), (36, 4), (4, 36), (20, 20)]);
    assert_eq!([Color::RED, Color::RED, Color::RED, Color::WHITE], drawn);
    assert_eq!((1, 1), (context.uploaded_image_count(), context.upload_count()), "one image, one texture");

    // A bitmap is another image with each draw, of the same pixels.
    drop((image, picture, paint));
    for _ in 0..3 {
        surface.canvas().draw_image(red.as_image(), (16.0, 16.0), None);
        context.flush();
    }
    assert_eq!(1, context.upload_count(), "its texture is used again");
    assert_eq!(Color::RED, read(&mut surface, [(20, 20); 4])[0]);
    for _ in 0..4 {
        context.flush();
    }
    assert_eq!(0, context.uploaded_image_count(), "nobody has the image, and it was not drawn again");

    // While the context itself is in use there is a texture for the draw alone.
    let blue = of(Color::BLUE).as_image();
    context.with_recorder(|_| {
        surface.canvas().draw_image(&blue, (16.0, 16.0), None);
    });
    assert_eq!(Color::BLUE, read(&mut surface, [(20, 20); 4])[0]);
    assert_eq!(0, context.uploaded_image_count());

    drop(surface);
    target.dispose();
}

/// Collects what is logged on the thread of the test.
#[derive(Default)]
struct LogSink {
    messages: RefCell<Vec<String>>,
}

impl ILogSink for LogSink {
    fn is_enabled(&self, _level: LogEventLevel, _area: &str) -> bool {
        true
    }

    fn log(&self, _level: LogEventLevel, _area: &str, _source: Option<&dyn Any>, message_template: &str) {
        self.messages.borrow_mut().push(message_template.to_string());
    }

    fn log_with_values(
        &self,
        level: LogEventLevel,
        area: &str,
        source: Option<&dyn Any>,
        message_template: &str,
        _property_values: &[&dyn std::fmt::Display],
    ) {
        self.log(level, area, source, message_template);
    }
}

#[test]
fn graphite_reports_an_image_it_cannot_upload_once() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let sink = Rc::new(LogSink::default());
    let previous = Logger::set_thread_sink(Some(sink.clone()));

    // Wider than any texture of the device.
    let info = skia_safe::ImageInfo::new_a8((100_000, 1));
    let too_wide = skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(&vec![255u8; 100_000]), 100_000)
        .expect("a raster image");

    let drawn = target.gr_context.drawable_image(&too_wide, false);
    assert!(!drawn.is_texture_backed());
    assert_eq!(too_wide.unique_id(), drawn.unique_id());
    drop(drawn);
    // The failure is remembered: asking again neither uploads nor reports.
    for mipmapped in [false, true, false] {
        assert_eq!(too_wide.unique_id(), target.gr_context.drawable_image(&too_wide, mipmapped).unique_id());
    }
    assert_eq!(1, target.gr_context.uploaded_image_count());
    let messages = sink.messages.borrow().clone();
    assert_eq!(1, messages.len(), "{messages:?}");
    assert!(messages[0].starts_with("Unable to upload"), "{messages:?}");

    // The entry goes with the image, as that of an uploaded one.
    drop(too_wide);
    target.gr_context.flush();
    assert_eq!(0, target.gr_context.uploaded_image_count());

    Logger::set_thread_sink(previous);
    target.dispose();
}

// ---------------------------------------------------------------------------
// External objects
// ---------------------------------------------------------------------------

/// The external objects feature of the Metal GPU over a device whose own
/// feature is a double: it hands out a texture of the test as the imported
/// image and records the waits and signals. Not from upstream, which has no
/// tests of the feature.
mod external_objects {
    use super::*;
    use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, PlatformGraphicsExternalImageFormat,
        PlatformGraphicsExternalImageProperties, PlatformHandle,
    };
    use ferroui_base::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
    use skia_safe::{PixelGeometry, SurfaceProps, SurfacePropsFlags};
    use std::panic::{catch_unwind, AssertUnwindSafe};

    type Log = Rc<RefCell<Vec<String>>>;

    struct FakeExternalObjects {
        log: Log,
    }

    impl IMetalExternalObjectsFeature for FakeExternalObjects {
        fn supported_image_handle_types(&self) -> Vec<String> {
            vec!["IOSurfaceRef".to_string()]
        }

        fn supported_semaphore_types(&self) -> Vec<String> {
            vec!["MetalSharedEvent".to_string()]
        }

        fn device_luid(&self) -> Option<Vec<u8>> {
            Some(vec![1, 2, 3])
        }

        fn get_synchronization_capabilities(
            &self,
            _image_handle_type: &str,
        ) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::TIMELINE_SEMAPHORES
        }

        fn import_image(
            &self,
            handle: Rc<dyn IPlatformHandle>,
            properties: PlatformGraphicsExternalImageProperties,
        ) -> Rc<dyn IMetalExternalTexture> {
            Rc::new(FakeTexture {
                log: self.log.clone(),
                texture: handle.handle() as Id,
                width: properties.width,
                height: properties.height,
            })
        }

        fn import_shared_event(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IMetalSharedEvent> {
            Rc::new(FakeEvent { log: self.log.clone(), id: handle.handle() })
        }

        fn submit_wait(&self, event: &dyn IMetalSharedEvent, wait_for_value: u64) {
            self.log.borrow_mut().push(format!("SubmitWait({}, {wait_for_value})", event.handle() as usize));
        }

        fn submit_signal(&self, event: &dyn IMetalSharedEvent, signal_value: u64) {
            self.log.borrow_mut().push(format!("SubmitSignal({}, {signal_value})", event.handle() as usize));
        }
    }

    struct FakeTexture {
        log: Log,
        texture: Id,
        width: i32,
        height: i32,
    }

    impl IMetalExternalTexture for FakeTexture {
        fn width(&self) -> i32 {
            self.width
        }

        fn height(&self) -> i32 {
            self.height
        }

        fn samples(&self) -> i32 {
            1
        }

        fn handle(&self) -> *mut c_void {
            self.texture
        }

        fn dispose(&self) {
            self.log.borrow_mut().push("the texture is disposed".to_string());
        }
    }

    struct FakeEvent {
        log: Log,
        id: isize,
    }

    impl IMetalSharedEvent for FakeEvent {
        fn handle(&self) -> *mut c_void {
            self.id as *mut c_void
        }

        fn dispose(&self) {
            self.log.borrow_mut().push(format!("the event {} is disposed", self.id));
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// The Metal device of the test with an external objects feature.
    struct ExternalObjectsDevice {
        weak_self: Weak<ExternalObjectsDevice>,
        inner: Rc<TestMetalDevice>,
        feature: Rc<FakeExternalObjects>,
    }

    impl ExternalObjectsDevice {
        fn new(inner: Rc<TestMetalDevice>, log: Log) -> Rc<Self> {
            Rc::new_cyclic(|weak_self| Self {
                weak_self: weak_self.clone(),
                inner,
                feature: Rc::new(FakeExternalObjects { log }),
            })
        }
    }

    impl IOptionalFeatureProvider for ExternalObjectsDevice {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalDevice>() {
                let device: Rc<dyn IMetalDevice> = self.weak_self.upgrade()?;
                return Some(Rc::new(device));
            }
            if feature_type == TypeId::of::<dyn IMetalExternalObjectsFeature>() {
                let feature: Rc<dyn IMetalExternalObjectsFeature> = self.feature.clone();
                return Some(Rc::new(feature));
            }
            None
        }
    }

    impl IPlatformGraphicsContext for ExternalObjectsDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IMetalDevice for ExternalObjectsDevice {
        fn device(&self) -> *mut c_void {
            self.inner.device
        }
        fn command_queue(&self) -> *mut c_void {
            self.inner.queue
        }
    }

    fn external_objects(context: &ferroui_skia_core::SkiaContext) -> Option<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>> {
        context
            .public_features()
            .get(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())?
            .downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>()
            .cloned()
    }

    fn take(log: &Log) -> Vec<String> {
        std::mem::take(&mut *log.borrow_mut())
    }

    /// The colors of the middle of the upper and of the lower half of a
    /// 32x32 bitmap that lives on the GPU.
    fn halves(
        gr_context: &crate::graphite::GraphiteGrContext,
        bitmap: &ImmutableBitmap,
    ) -> (skia_safe::Color, skia_safe::Color) {
        let image = bitmap.image();
        let info = skia_safe::ImageInfo::new((32, 32), ColorType::BGRA8888, skia_safe::AlphaType::Premul, None);
        let props = SurfaceProps::new(SurfacePropsFlags::default(), PixelGeometry::RGBH);
        let mut surface = gr_context.create_surface(&info, &props).expect("an offscreen surface");
        surface.canvas().draw_image(&image, (0.0, 0.0), None);
        let raster = gr_context.snapshot_to_raster(&mut surface).expect("the surface can be read back");
        let pixmap = raster.peek_pixels().unwrap();
        (pixmap.get_color((16, 8)), pixmap.get_color((16, 24)))
    }

    #[test]
    fn a_metal_gpu_has_the_external_objects_of_its_device_only() {
        let Some(metal) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };

        let context = ferroui_skia_core::SkiaContext::new(Some(super::super::SkiaMetalGpu::new(metal.clone(), None, None)));
        assert!(external_objects(&context).is_none());
        context.dispose();

        let device = ExternalObjectsDevice::new(metal, Log::default());
        let context = ferroui_skia_core::SkiaContext::new(Some(super::super::SkiaMetalGpu::new(device, None, None)));
        let feature = external_objects(&context).expect("the feature of the GPU");

        assert_eq!(vec!["IOSurfaceRef".to_string()], feature.supported_image_handle_types());
        assert_eq!(vec!["MetalSharedEvent".to_string()], feature.supported_semaphore_types());
        assert_eq!(None, feature.supported_dma_buf_formats());
        assert_eq!(
            CompositionGpuImportedImageSynchronizationCapabilities::TIMELINE_SEMAPHORES,
            feature.get_synchronization_capabilities("IOSurfaceRef")
        );
        assert_eq!(Some(vec![1, 2, 3]), feature.device_luid());
        assert_eq!(None, feature.device_uuid());

        drop(feature);
        context.dispose();
    }

    #[test]
    fn an_imported_image_is_copied_between_the_wait_and_the_signal() {
        let Some(metal) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };

        let log = Log::default();
        let device = ExternalObjectsDevice::new(metal.clone(), log.clone());
        let gpu = super::super::SkiaMetalGpu::new(device, None, None);
        let gr_context = gpu.gr_context();
        let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
        let feature = external_objects(&context).expect("the feature of the GPU");

        // The image: a texture whose upper half is red and whose lower half
        // is blue.
        // SAFETY: the device handle is valid for the lifetime of `metal`.
        let texture = unsafe { create_texture(metal.device, 32, 32) };
        assert!(!texture.is_null());
        // SAFETY: `texture` is alive until it is released below.
        let backend_texture = unsafe { backend_textures::make_metal((32, 32), texture) };
        let mut surface = gr_context
            .with_recorder(|recorder| {
                surfaces::wrap_backend_texture(recorder, &backend_texture, ColorType::BGRA8888, None, None)
            })
            .expect("the texture can be wrapped");
        let mut paint = skia_safe::Paint::default();
        paint.set_color(skia_safe::Color::RED);
        paint.set_anti_alias(false);
        surface.canvas().clear(skia_safe::Color::BLUE);
        surface.canvas().draw_rect(skia_safe::Rect::from_xywh(0.0, 0.0, 32.0, 16.0), &paint);
        drop(surface);
        gr_context.flush();

        let handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(texture as isize, Some("IOSurfaceRef")));
        let wait = feature.import_semaphore(Rc::new(PlatformHandle::new(1, Some("MetalSharedEvent"))));
        let signal = feature.import_semaphore(Rc::new(PlatformHandle::new(2, Some("MetalSharedEvent"))));

        for top_left_origin in [true, false] {
            let image = feature.import_image(
                handle.clone(),
                PlatformGraphicsExternalImageProperties {
                    width: 32,
                    height: 32,
                    format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                    top_left_origin,
                    ..Default::default()
                },
            );
            assert!(take(&log).is_empty());

            let snapshot = image.snapshot_with_timeline_semaphores(&wait, 3, &signal, 4);
            assert_eq!(vec!["SubmitWait(1, 3)", "SubmitSignal(2, 4)"], take(&log));
            assert_eq!(PixelSize::new(32, 32), snapshot.pixel_size());

            let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().expect("a bitmap of the backend");
            let (upper, lower) = halves(&gr_context, bitmap);
            if top_left_origin {
                assert_eq!((skia_safe::Color::RED, skia_safe::Color::BLUE), (upper, lower));
            } else {
                // The first row of the texture is the bottom one of the image.
                assert_eq!((skia_safe::Color::BLUE, skia_safe::Color::RED), (upper, lower));
            }

            // Metal supports automatic IOSurfaceRef synchronization (#1759) in addition to shared events.
            let auto_snapshot = image.snapshot_with_automatic_sync();
            assert_eq!(PixelSize::new(32, 32), auto_snapshot.pixel_size());
            let auto_bitmap = auto_snapshot
                .as_any()
                .downcast_ref::<ImmutableBitmap>()
                .expect("a bitmap of the backend");
            let (auto_upper, auto_lower) = halves(&gr_context, auto_bitmap);
            if top_left_origin {
                assert_eq!((skia_safe::Color::RED, skia_safe::Color::BLUE), (auto_upper, auto_lower));
            } else {
                assert_eq!((skia_safe::Color::BLUE, skia_safe::Color::RED), (auto_upper, auto_lower));
            }
            auto_snapshot.dispose();

            // Keyed mutex and binary semaphores are still unsupported on Metal.
            assert!(catch_unwind(AssertUnwindSafe(|| image.snapshot_with_keyed_mutex(0, 1))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| image.snapshot_with_semaphores(&wait, &signal))).is_err());
            assert!(take(&log).is_empty());

            snapshot.dispose();
            image.dispose();
            assert_eq!(vec!["the texture is disposed"], take(&log));
        }

        wait.dispose();
        signal.dispose();
        assert_eq!(vec!["the event 1 is disposed", "the event 2 is disposed"], take(&log));

        drop(feature);
        context.dispose();
        drop(gr_context);

        // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no
        // longer references the texture.
        unsafe { send(texture, sel(b"release\0")) };
    }
}

/// The lights and the pixel operations of the compositor drawn by Graphite
/// on a Metal device match the raster backend, which the tests of
/// `composition_effect_tests.rs` compare with the exact light and the CPU
/// reference: the same SkSL programs, so the results differ by the
/// rounding of the GPU only (2 levels: a blend and a layer composition each
/// round once; 3 for vivid light, see below).
#[test]
fn graphite_evaluates_the_lights_and_the_pixel_operations_as_the_raster_backend() {
    use ferroui_base::media::BoxShadows;
    use ferroui_base::platform::PixelOperation;
    use ferroui_base::rendering::composition::effects::BlendEffectMode;
    const WIDTH: i32 = 48;
    const HEIGHT: i32 = 48;
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    crate::register_factories();
    let render_interface = PlatformRenderInterface::default();
    let context = render_interface.create_backend_context(Some(device.clone()));
    let raster_context = render_interface.create_backend_context(None);
    let bounds = Rect::new(0.0, 0.0, WIDTH as f64, HEIGHT as f64);
    let modes = [
        ("multiply", BlendEffectMode::Multiply),
        ("screen", BlendEffectMode::Screen),
        ("overlay", BlendEffectMode::Overlay),
        ("color dodge", BlendEffectMode::ColorDodge),
        ("vivid light", BlendEffectMode::VividLight),
    ];
    for (name, mode) in modes {
        let draw = |dc: &mut dyn IDrawingContextImpl| {
            let bg = ImmutableSolidColorBrush::new(Color::from_argb(255, 190, 95, 60));
            let fg = ImmutableSolidColorBrush::new(Color::from_argb(220, 60, 150, 210));
            let layers = dc.as_drawing_context_impl_with_layer_effects().unwrap();
            assert!(layers.push_pixel_operation(
                bounds,
                &PixelOperation::Blend {
                    mode,
                    noise_grid: Rect::default(),
                    noise_size: PixelSize::default(),
                },
            ));
            layers.draw_rectangle(Some(&bg), None, RoundedRect::from_rect(bounds), &BoxShadows::default());
            layers.next_pixel_operation_source();
            layers.draw_rectangle(
                Some(&fg),
                None,
                RoundedRect::from_rect(Rect::new(8.0, 8.0, 32.0, 32.0)),
                &BoxShadows::default(),
            );
            layers.pop_pixel_operation();
        };
        let layer = context.create_offscreen_render_target(PixelSize::new(WIDTH, HEIGHT), Vector::new(1.0, 1.0), true);
        let mut drawing_context = layer.create_drawing_context();
        drawing_context.clear(Colors::TRANSPARENT);
        draw(&mut *drawing_context);
        drawing_context.dispose();
        let target = layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap();
        let snapshot = target.create_non_affined_snapshot();
        let snapshot = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();

        let raster_layer =
            raster_context.create_offscreen_render_target(PixelSize::new(WIDTH, HEIGHT), Vector::new(1.0, 1.0), true);
        let mut raster_dc = raster_layer.create_drawing_context();
        raster_dc.clear(Colors::TRANSPARENT);
        draw(&mut *raster_dc);
        raster_dc.dispose();
        let raster_target = raster_layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap();
        let raster_snapshot = raster_target.create_shared_snapshot();
        let raster_snapshot = raster_snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();

        let mut largest = 0;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let gpu = pixel(snapshot, x, y);
                let raster = pixel(raster_snapshot, x, y);
                for (a, b) in [(gpu.0, raster.0), (gpu.1, raster.1), (gpu.2, raster.2), (gpu.3, raster.3)] {
                    largest = largest.max((i32::from(a) - i32::from(b)).abs());
                }
            }
        }
        let tolerance = if name == "vivid light" { 3 } else { 2 };
        assert!(largest <= tolerance, "{name}: Graphite is within {tolerance} levels of raster: {largest}");
        raster_layer.dispose();
        layer.dispose();
    }
    raster_context.dispose();
    context.dispose();
}

/// The clips of rounded rectangles a GPU clip stack cannot apply analytically are coverage shaders
/// on Graphite: never a clip the GPU would rasterize on the CPU.
#[test]
fn graphite_clips_rotated_rounded_rectangles_with_coverage_shaders() {
    use ferroui_base::media::BoxShadows;
    use ferroui_skia_core::rounded_clip_counts;
    const SIZE: i32 = 64;
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    crate::register_factories();
    let render_interface = PlatformRenderInterface::default();
    let context = render_interface.create_backend_context(Some(device.clone()));
    let (shaders_before, masks_before) = rounded_clip_counts();
    let fill = ImmutableSolidColorBrush::new(Colors::WHITE);
    let rrect = RoundedRect::from_radius_xy(Rect::new(10.0, 10.0, 40.0, 32.0), 8.0, 8.0);
    for frame in 0..3 {
        let layer = context.create_offscreen_render_target(PixelSize::new(SIZE, SIZE), Vector::new(1.0, 1.0), true);
        let mut dc = layer.create_drawing_context();
        dc.clear(Colors::TRANSPARENT);
        let m = ferroui_base::Matrix::create_rotation(0.25)
            * ferroui_base::Matrix::create_translation(4.0, -0.25 * frame as f64);
        dc.set_transform(m);
        dc.push_clip_rounded(rrect);
        dc.draw_rectangle(
            Some(&fill),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, SIZE as f64, SIZE as f64)),
            &BoxShadows::default(),
        );
        dc.pop_clip();
        dc.dispose();
        layer.dispose();
    }
    let (shaders, masks) = rounded_clip_counts();
    assert_eq!(shaders_before + 3, shaders);
    assert_eq!(masks_before, masks, "no clip was left to the GPU's clip stack");
    context.dispose();
}

/// The prewarm of the runtime effects on Graphite: every program compiles
/// and is drawn once, and nothing is left drawn.
#[test]
fn graphite_prewarms_the_runtime_effects_without_drawing_anything() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    crate::register_factories();
    let render_interface = PlatformRenderInterface::default();
    let context = render_interface.create_backend_context(Some(device.clone()));
    let layer = context.create_offscreen_render_target(PixelSize::new(16, 16), Vector::new(1.0, 1.0), true);
    let mut drawing_context = layer.create_drawing_context();
    drawing_context.clear(Colors::TRANSPARENT);
    let skia = drawing_context.as_any_mut().downcast_mut::<DrawingContextImpl>().unwrap();
    assert_eq!(7, skia.prewarm_runtime_effects());
    drawing_context.dispose();
    let target = layer.as_any().downcast_ref::<SurfaceRenderTarget>().unwrap();
    let snapshot = target.create_non_affined_snapshot();
    let snapshot = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    for y in 0..16 {
        for x in 0..16 {
            assert_eq!(0, pixel(snapshot, x, y).3, "({x}, {y}) is left as it was");
        }
    }
    layer.dispose();
    context.dispose();
}

// ---------------------------------------------------------------------------
// The prewarm of the GPU pipelines (#437)
// ---------------------------------------------------------------------------

/// A Graphite prewarm draws onto a recorder of its own, whose recording (where
/// the pipelines compile) a thread of its own makes; the prewarm records
/// nothing afterwards, and the context of the frames is untouched.
#[test]
fn graphite_prewarms_pipelines_on_a_recorder_and_a_thread_of_their_own() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let gpu = super::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let prewarm = gr_context.begin_prewarm().expect("Graphite prewarms on a recorder of its own");
    let prewarm_context = prewarm
        .gr_context
        .as_any()
        .downcast_ref::<crate::graphite::GraphitePrewarmContext>()
        .expect("the context of a Graphite prewarm");
    let info = skia_safe::ImageInfo::new((64, 64), ColorType::N32, skia_safe::AlphaType::Premul, None);
    let props = skia_safe::SurfaceProps::default();
    {
        let mut surface = prewarm.gr_context.create_surface(&info, &props).expect("a surface of the prewarm");
        // A blur and an advanced blend layer, as the acrylic draws them.
        let mut paint = skia_safe::Paint::default();
        paint.set_image_filter(skia_safe::image_filters::blur((8.0, 8.0), None, None, None));
        surface.canvas().draw_rect(skia_safe::Rect::from_wh(32.0, 32.0), &paint);
        let mut layer = skia_safe::Paint::default();
        layer.set_blend_mode(skia_safe::BlendMode::Luminosity);
        surface.canvas().save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&layer));
        surface.canvas().draw_color(skia_safe::Color::RED, None);
        surface.canvas().restore();
    }
    let thread = prewarm_context.finish().expect("a thread compiles the pipelines");
    assert!(thread.join().expect("the thread ends"), "the recording is made");

    assert!(prewarm_context.is_finished());
    assert!(prewarm.gr_context.create_surface(&info, &props).is_none(), "a finished prewarm records nothing");
    assert!(prewarm_context.finish().is_none(), "a prewarm is finished once");
    assert!(gr_context.create_surface(&info, &props).is_some());
}

/// The animation prewarm never submits its draws to the GPU or changes
/// the live surface, and finishes on a worker rather than the render thread.
#[test]
fn animation_prewarm_compiles_off_thread_without_changing_the_live_surface() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    target.draw(|context| context.clear(Colors::BLUE));
    let prewarm = target.gr_context.begin_prewarm().unwrap();
    let prewarm_context = prewarm
        .gr_context
        .as_any()
        .downcast_ref::<crate::graphite::GraphitePrewarmContext>()
        .unwrap();
    let info = skia_safe::ImageInfo::new(
        (512, 512),
        ColorType::N32,
        skia_safe::AlphaType::Premul,
        None,
    );
    let surface = prewarm
        .gr_context
        .create_surface(&info, &skia_safe::SurfaceProps::default())
        .unwrap();
    {
        let mut context = ferroui_skia_core::DrawingContextImpl::new(
            ferroui_skia_core::CreateInfo {
                surface: Some(surface),
                gr_context: Some(prewarm.gr_context.clone()),
                ..ferroui_skia_core::CreateInfo::default()
            },
            Vec::new(),
        );
        ferroui_skia_core::__internal::prewarm_animation_pipelines(&mut context);
        context.dispose();
    }
    let thread = prewarm_context.finish().unwrap();
    assert_ne!(thread.thread().id(), std::thread::current().id());
    assert!(
        thread.join().unwrap(),
        "the shadow and image draws made a recording"
    );
    assert!(prewarm_context.is_finished());
    // A prewarm recording is dropped rather than submitted to the GPU.
    let snapshot = target.snapshot();
    let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    for y in 0..64 {
        for x in 0..64 {
            assert_eq!(BLUE, pixel(bitmap, x, y));
        }
    }
    target.dispose();
}

/// The prewarm of `render_target`, asked for until it draws: it is put off while the context compiles pipelines, as
/// the compositor asks again after the next frame.
fn prewarm_when_nothing_compiles(
    render_target: &dyn IRenderTarget,
    scene_info: &RenderTargetSceneInfo,
    paint: &mut dyn FnMut(&mut dyn IDrawingContextImpl),
) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !render_target.prewarm(scene_info, paint) {
        if !render_target.is_prewarm_put_off() || std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    assert!(!render_target.is_prewarm_put_off());
    true
}

/// The render target of a window prewarms with the drawing context of its
/// frames, offscreen: nothing is presented. With the option off it does not.
#[test]
fn a_graphite_render_target_prewarms_off_its_frames() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    let size = PixelSize::new(32, 32);
    // SAFETY: the device handle is valid for the lifetime of `device`.
    let texture = unsafe { create_texture(device.device, 32, 32) };
    assert!(!texture.is_null());
    let presented = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let surface: std::sync::Arc<dyn IPlatformRenderSurface> =
        std::sync::Arc::new(TextureSurface { texture: texture as usize, size, presented: presented.clone(), waits: Waits::default() });
    let context = ferroui_skia_core::SkiaContext::new(Some(super::SkiaMetalGpu::new(device.clone(), None, None)));
    let render_target = context.create_render_target(std::slice::from_ref(&surface));

    let scene_info = RenderTargetSceneInfo::new(size, 2.0, CompositionTransparencyLevel::None);
    let (mut drawing_context, _) = render_target.create_drawing_context(&scene_info);
    drawing_context.clear(Colors::BLUE);
    drawing_context.dispose();
    assert_eq!(1, presented.load(std::sync::atomic::Ordering::SeqCst));

    let prewarm_scene = RenderTargetSceneInfo::new(PixelSize::new(256, 256), 2.0, CompositionTransparencyLevel::None);
    let mut painted = 0;
    let prewarmed = prewarm_when_nothing_compiles(&*render_target, &prewarm_scene, &mut |context| {
        painted += 1;
        let blur = ferroui_base::media::ImmutableBlurEffect::new(30.0);
        if let Some(effects) = context.as_drawing_context_impl_with_effects() {
            effects.push_effect(Some(Rect::new(0.0, 0.0, 64.0, 64.0)), &blur);
        }
        context.draw_rectangle(
            Some(&red()),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
            &BoxShadows::default(),
        );
        if let Some(effects) = context.as_drawing_context_impl_with_effects() {
            effects.pop_effect();
        }
    });
    assert!(prewarmed);
    assert_eq!(1, painted);
    assert_eq!(1, presented.load(std::sync::atomic::Ordering::SeqCst), "a prewarm presents nothing");

    let scope = ferroui_base::FerroLocator::enter_scope();
    ferroui_base::FerroLocator::current_mutable().bind_to_self(Rc::new(ferroui_skia_core::SkiaOptions {
        prewarm_effect_pipelines: false,
        ..ferroui_skia_core::SkiaOptions::default()
    }));
    let mut called = false;
    assert!(!render_target.prewarm(&prewarm_scene, &mut |_: &mut dyn IDrawingContextImpl| called = true));
    assert!(!called, "the option turns the prewarm off");
    scope.dispose();

    render_target.dispose();
    context.dispose();

    // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no longer
    // references the texture.
    unsafe { send(texture, sel(b"release\0")) };
}

/// The custom effects FerroUI ships, drawn as their graphs by Graphite on
/// the Metal device (#455, E2): the colour matrix layers and the drop
/// shadow of the glow on the GPU, compared with the CPU reference of each
/// effect applied to the same scene drawn plain by Graphite.
#[test]
fn graphite_draws_the_library_effects_as_their_cpu_references() {
    use ferroui_base::media::effects::library::{
        BrightnessContrastEffect, EdgeDetectEffect, GlowEffect, GrayscaleEffect, InvertEffect, SaturationEffect,
        SepiaEffect, SharpenEffect, TintEffect,
    };
    use ferroui_base::media::effects::ImmutableCustomEffect;
    use ferroui_base::rendering::composition::effects::{pop_custom_effect_graph, push_custom_effect_graph};

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    const SIZE: i32 = 64;
    fn scene(context: &mut dyn IDrawingContextImpl) {
        let solid = |color: Color| ImmutableSolidColorBrush::new(color);
        let square = |x: f64, y: f64, w: f64, h: f64| RoundedRect::from_rect(Rect::new(x, y, w, h));
        context.push_render_options(aliased());
        context.draw_rectangle(Some(&solid(Colors::RED)), None, square(16.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let steel_blue = Color::from_rgb(48, 128, 192);
        context.draw_rectangle(Some(&solid(steel_blue)), None, square(32.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let orange = Color::from_argb(128, 255, 128, 0);
        context.draw_rectangle(Some(&solid(orange)), None, square(16.0, 32.0, 30.0, 14.0), &BoxShadows::default());
        context.pop_render_options();
    }
    // The premultiplied RGBA pixels of the target, read back once.
    fn pixels(target: &GraphiteTarget) -> Vec<u8> {
        let snapshot = target.snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                // `pixel` gives the colour un-premultiplied.
                let (r, g, b, a) = pixel(bitmap, x, y);
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                rgba.extend_from_slice(&[premultiply(r), premultiply(g), premultiply(b), a]);
            }
        }
        rgba
    }

    let effects = [
        (ImmutableCustomEffect::new(TintEffect { color: Colors::TEAL, strength: 0.6 }), 3u8),
        (ImmutableCustomEffect::new(GrayscaleEffect { amount: 0.8 }), 3),
        (ImmutableCustomEffect::new(SepiaEffect { amount: 0.9 }), 3),
        (ImmutableCustomEffect::new(SaturationEffect { saturation: 1.7 }), 3),
        (ImmutableCustomEffect::new(BrightnessContrastEffect { brightness: 0.1, contrast: 1.4 }), 3),
        (ImmutableCustomEffect::new(InvertEffect { amount: 1.0 }), 3),
        (ImmutableCustomEffect::new(GlowEffect { color: Colors::BLUE, blur_radius: 3.0, intensity: 0.8 }), 14),
        // The convolutions of E3: Skia's matrix convolution on the GPU.
        (ImmutableCustomEffect::new(SharpenEffect { strength: 0.8 }), 4),
        (ImmutableCustomEffect::new(EdgeDetectEffect { strength: 1.0 }), 4),
    ];
    for (effect, largest) in effects {
        let plain = GraphiteTarget::new(&device);
        plain.draw(|context| {
            context.clear(Colors::TRANSPARENT);
            scene(context);
        });
        let mut expected = pixels(&plain);
        plain.dispose();
        assert!(effect.cpu_reference(&mut expected, SIZE as usize, SIZE as usize, 1.0), "{effect}");

        let target = GraphiteTarget::new(&device);
        target.draw(|context| {
            context.clear(Colors::TRANSPARENT);
            let bounds = Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE));
            assert!(push_custom_effect_graph(context, &effect, bounds));
            scene(context);
            assert!(pop_custom_effect_graph(context, &effect, bounds));
        });
        let actual = pixels(&target);
        target.dispose();
        let most = expected.iter().zip(&actual).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        let total: u64 = expected.iter().zip(&actual).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = total as f64 / expected.len() as f64;
        assert!(most <= largest && mean <= 0.75, "{effect}: largest difference {most}, mean {mean}");
    }
}

/// The runtime shader effects of the library drawn by Graphite on the Metal
/// device (#455, E4): the SkSL programs on the GPU (the content of a
/// content-sampling program the layer's texture, an overlay drawn into the
/// layer), compared with the CPU reference of each effect applied to the same
/// scene drawn plain by Graphite.
#[test]
fn graphite_draws_the_library_shader_effects_as_their_cpu_references() {
    use ferroui_base::media::effects::library::{
        GridShaderEffect, PixelateEffect, ScanlineShaderEffect, SpotlightShaderEffect,
    };
    use ferroui_base::media::effects::ImmutableCustomEffect;

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    const SIZE: i32 = 64;
    fn scene(context: &mut dyn IDrawingContextImpl) {
        let solid = |color: Color| ImmutableSolidColorBrush::new(color);
        let square = |x: f64, y: f64, w: f64, h: f64| RoundedRect::from_rect(Rect::new(x, y, w, h));
        context.push_render_options(aliased());
        context.draw_rectangle(Some(&solid(Colors::RED)), None, square(16.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let steel_blue = Color::from_rgb(48, 128, 192);
        context.draw_rectangle(Some(&solid(steel_blue)), None, square(32.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let orange = Color::from_argb(128, 255, 128, 0);
        context.draw_rectangle(Some(&solid(orange)), None, square(16.0, 32.0, 30.0, 14.0), &BoxShadows::default());
        context.pop_render_options();
    }
    // The premultiplied RGBA pixels of the target, read back once.
    fn pixels(target: &GraphiteTarget) -> Vec<u8> {
        let snapshot = target.snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                // `pixel` gives the colour un-premultiplied.
                let (r, g, b, a) = pixel(bitmap, x, y);
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                rgba.extend_from_slice(&[premultiply(r), premultiply(g), premultiply(b), a]);
            }
        }
        rgba
    }

    let spotlight = SpotlightShaderEffect { center_x: 0.4, center_y: 0.5, radius: 0.5, strength: 0.8, color: Colors::ORANGE };
    let effects = [
        (ImmutableCustomEffect::new(PixelateEffect { cell_size: 6.0 }), 3u8),
        (ImmutableCustomEffect::new(ScanlineShaderEffect { spacing: 4.0, strength: 0.5 }), 3),
        (ImmutableCustomEffect::new(spotlight), 4),
        // The grid (#580), masked by the content as the other overlays.
        (ImmutableCustomEffect::new(GridShaderEffect { cell_size: 8.0, strength: 0.6, ..GridShaderEffect::default() }), 3),
    ];
    for (effect, largest) in effects {
        assert!(effect.has_shader(), "{effect}");
        let plain = GraphiteTarget::new(&device);
        plain.draw(|context| {
            context.clear(Colors::TRANSPARENT);
            scene(context);
        });
        let mut expected = pixels(&plain);
        plain.dispose();
        assert!(effect.cpu_reference(&mut expected, SIZE as usize, SIZE as usize, 1.0), "{effect}");

        let target = GraphiteTarget::new(&device);
        target.draw(|context| {
            context.clear(Colors::TRANSPARENT);
            let bounds = Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE));
            context.as_drawing_context_impl_with_effects().expect("effects").push_effect(Some(bounds), &effect);
            scene(context);
            context.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
        });
        let actual = pixels(&target);
        target.dispose();
        let most = expected.iter().zip(&actual).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        let total: u64 = expected.iter().zip(&actual).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = total as f64 / expected.len() as f64;
        assert!(most <= largest && mean <= 0.75, "{effect}: largest difference {most}, mean {mean}");
    }
}

/// The interactive effects of the library drawn by Graphite on the Metal device (#455, E7): the
/// overlays within a few levels of their CPU references, the programs that move the content
/// within a mean of a level and a half with at most 1% of the pixels further (the texel a moved coordinate
/// falls in can differ by the last bit of the GPU's `sin` and `exp` at the edge of a square), and
/// frames that change only their uniforms compile no program.
#[test]
fn graphite_draws_the_interactive_effects_as_their_cpu_references() {
    use ferroui_base::media::effects::library::{
        BurningFlameShaderEffect, PointerSpotlightShaderEffect, ReactiveGridShaderEffect, WaterRippleShaderEffect,
    };
    use ferroui_base::media::effects::ImmutableCustomEffect;
    use ferroui_base::Point;

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    const SIZE: i32 = 64;
    fn scene(context: &mut dyn IDrawingContextImpl) {
        let solid = |color: Color| ImmutableSolidColorBrush::new(color);
        let square = |x: f64, y: f64, w: f64, h: f64| RoundedRect::from_rect(Rect::new(x, y, w, h));
        context.push_render_options(aliased());
        context.draw_rectangle(Some(&solid(Colors::RED)), None, square(16.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let steel_blue = Color::from_rgb(48, 128, 192);
        context.draw_rectangle(Some(&solid(steel_blue)), None, square(32.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let orange = Color::from_argb(128, 255, 128, 0);
        context.draw_rectangle(Some(&solid(orange)), None, square(16.0, 32.0, 30.0, 14.0), &BoxShadows::default());
        context.pop_render_options();
    }
    // The premultiplied RGBA pixels of the target, read back once.
    fn pixels(target: &GraphiteTarget) -> Vec<u8> {
        let snapshot = target.snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (r, g, b, a) = pixel(bitmap, x, y);
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                rgba.extend_from_slice(&[premultiply(r), premultiply(g), premultiply(b), a]);
            }
        }
        rgba
    }
    let effects = |t: f64| {
        let mut ripple = WaterRippleShaderEffect { pointer_x: 0.3 + 0.4 * t, is_pointer_over: true, ..WaterRippleShaderEffect::default() };
        ripple.spawn_ripple(Point::new(0.45, 0.55), 1.0);
        ripple.ripples[0].age = 0.2 + 0.3 * t;
        [
            ImmutableCustomEffect::new(PointerSpotlightShaderEffect {
                pointer_x: 0.3 + 0.4 * t,
                is_pointer_over: true,
                radius: 0.4,
                ..PointerSpotlightShaderEffect::default()
            }),
            ImmutableCustomEffect::new(ReactiveGridShaderEffect {
                is_pointer_over: true,
                cell_size: 12.0,
                strength: 0.8,
                ..ReactiveGridShaderEffect::default()
            }),
            ImmutableCustomEffect::new(ripple),
            ImmutableCustomEffect::new(BurningFlameShaderEffect {
                burn_amount: 0.6 + 0.4 * t,
                flame_phase: 3.0 * t,
                ignition_y: 0.6,
                ..BurningFlameShaderEffect::default()
            }),
        ]
    };
    let mut compiled_after_first = None;
    for (frame, t) in [0.0, 0.5, 1.0].into_iter().enumerate() {
        for (index, effect) in effects(t).into_iter().enumerate() {
            let plain = GraphiteTarget::new(&device);
            plain.draw(|context| {
                context.clear(Colors::TRANSPARENT);
                scene(context);
            });
            let mut expected = pixels(&plain);
            plain.dispose();
            assert!(effect.cpu_reference(&mut expected, SIZE as usize, SIZE as usize, 1.0), "{effect}");

            let target = GraphiteTarget::new(&device);
            target.draw(|context| {
                context.clear(Colors::TRANSPARENT);
                let bounds = Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE));
                context.as_drawing_context_impl_with_effects().expect("effects").push_effect(Some(bounds), &effect);
                scene(context);
                context.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
            });
            let actual = pixels(&target);
            target.dispose();
            let total: u64 = expected.iter().zip(&actual).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            let mean = total as f64 / expected.len() as f64;
            let far = expected
                .chunks_exact(4)
                .zip(actual.chunks_exact(4))
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 4))
                .count();
            // The overlays as the other overlays; the programs that move the content with their
            // outliers.
            let (allowed, mean_allowed) = if index < 2 { (0, 0.75) } else { ((SIZE * SIZE / 100) as usize, 1.5) };
            assert!(far <= allowed && mean <= mean_allowed, "{effect}: {far} pixels differ by more than 4, mean {mean}");
        }
        let compiled = ferroui_skia_core::__internal::runtime_effect_compilation_count();
        match compiled_after_first {
            None => compiled_after_first = Some(compiled),
            Some(first) => assert_eq!(first, compiled, "frame {frame} compiled a program"),
        }
    }
}

/// The page transitions of the library drawn by Graphite (#455, E6): their
/// images are textures of the recorder, uploaded once (the upload count is
/// constant over frames that change only the progress), drawn as the CPU
/// references of the effects; and the textures are released once the
/// handles of the images are dropped.
#[test]
fn graphite_draws_the_page_transitions_from_textures_uploaded_once() {
    use ferroui_base::media::effects::library::{DissolveTransitionEffect, MaskTransitionEffect};
    use ferroui_base::media::effects::{EffectImage, ImmutableCustomEffect};

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    const SIZE: i32 = 64;
    fn scene(context: &mut dyn IDrawingContextImpl) {
        let solid = |color: Color| ImmutableSolidColorBrush::new(color);
        let square = |x: f64, y: f64, w: f64, h: f64| RoundedRect::from_rect(Rect::new(x, y, w, h));
        context.push_render_options(aliased());
        context.draw_rectangle(Some(&solid(Colors::RED)), None, square(16.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let orange = Color::from_argb(128, 255, 128, 0);
        context.draw_rectangle(Some(&solid(orange)), None, square(16.0, 32.0, 30.0, 14.0), &BoxShadows::default());
        context.pop_render_options();
    }
    // The premultiplied RGBA pixels of the target, read back once.
    fn pixels(target: &GraphiteTarget) -> Vec<u8> {
        let snapshot = target.snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (r, g, b, a) = pixel(bitmap, x, y);
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                rgba.extend_from_slice(&[premultiply(r), premultiply(g), premultiply(b), a]);
            }
        }
        rgba
    }
    fn image(pixel: impl Fn(i32, i32) -> [u8; 4]) -> EffectImage {
        let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                data.extend_from_slice(&pixel(x, y));
            }
        }
        let bitmap = ImmutableBitmap::from_pixels(
            PixelSize::new(SIZE, SIZE),
            Vector::new(96.0, 96.0),
            SIZE * 4,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &data,
        )
        .unwrap();
        EffectImage::from_impl(std::sync::Arc::new(bitmap))
    }
    fn transitions(progress: f64, from: &EffectImage, to: &EffectImage, pattern: &EffectImage) -> [ImmutableCustomEffect; 2] {
        [
            ImmutableCustomEffect::new(DissolveTransitionEffect {
                from_page: from.clone(),
                to_page: to.clone(),
                pattern: pattern.clone(),
                progress,
                center_x: 0.3,
                center_y: 0.6,
                ..DissolveTransitionEffect::default()
            }),
            ImmutableCustomEffect::new(MaskTransitionEffect {
                to_page: to.clone(),
                mask: pattern.clone(),
                progress,
                softness: 0.2,
            }),
        ]
    }
    fn draw(target: &GraphiteTarget, effect: Option<&ImmutableCustomEffect>) {
        target.draw(|context| {
            context.clear(Colors::TRANSPARENT);
            if let Some(effect) = effect {
                let bounds = Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE));
                context.as_drawing_context_impl_with_effects().expect("effects").push_effect(Some(bounds), effect);
            }
            scene(context);
            if effect.is_some() {
                context.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
            }
        });
    }

    let target = GraphiteTarget::new(&device);
    let uploads_before = target.gr_context.uploaded_image_count();
    {
        let from = image(|x, y| [(x * 4) as u8, (y * 4) as u8, 200, 255]);
        let to = image(|x, y| [40, (255 - x * 4) as u8, (y * 4) as u8, 255]);
        let pattern = image(|x, y| {
            let level = ((x * 37 + y * 91 + (x * y) % 17) % 256) as u8;
            [level, level, level, 255]
        });

        // Against the CPU references.
        draw(&target, None);
        let plain = pixels(&target);
        for effect in transitions(0.45, &from, &to, &pattern) {
            let mut expected = plain.clone();
            assert!(effect.cpu_reference(&mut expected, SIZE as usize, SIZE as usize, 1.0), "{effect}");
            draw(&target, Some(&effect));
            let actual = pixels(&target);
            let most = expected.iter().zip(&actual).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            let total: u64 = expected.iter().zip(&actual).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            let mean = total as f64 / expected.len() as f64;
            assert!(most <= 4 && mean <= 0.75, "{effect}: largest difference {most}, mean {mean}");
        }

        // Steady frames: the progress changes, the textures stay.
        let uploads = target.gr_context.upload_count();
        assert_eq!(uploads_before + 3, target.gr_context.uploaded_image_count(), "the three images are textures");
        for frame in 0..6 {
            for effect in transitions(0.1 * f64::from(frame), &from, &to, &pattern) {
                draw(&target, Some(&effect));
            }
            target.gr_context.flush();
            assert_eq!(uploads, target.gr_context.upload_count(), "frame {frame} uploaded an image");
        }
    }

    // The handles are dropped: the next frame drops the Skia images, its
    // flush the textures.
    draw(&target, None);
    target.gr_context.flush();
    assert_eq!(uploads_before, target.gr_context.uploaded_image_count(), "the textures are released");

    // New images in every frame: no more textures than a frame draws.
    for frame in 0..12 {
        let page = image(|x, y| [frame as u8 * 20, x as u8, y as u8, 255]);
        let effect = ImmutableCustomEffect::new(MaskTransitionEffect {
            to_page: page,
            progress: 0.5,
            softness: 1.0,
            ..MaskTransitionEffect::default()
        });
        draw(&target, Some(&effect));
        target.gr_context.flush();
        assert!(target.gr_context.uploaded_image_count() <= uploads_before + 1, "frame {frame}");
    }
    draw(&target, None);
    target.gr_context.flush();
    assert_eq!(uploads_before, target.gr_context.uploaded_image_count());
    target.dispose();
}

/// The custom effects FerroUI ships on Graphite at twice the scale, and their
/// prewarm by a render target of a window (#455, E9).
mod custom_effect_validation {
    use super::*;
    use ferroui_base::media::effects::library::{
        BrightnessContrastEffect, BurningFlameShaderEffect, DissolveTransitionEffect, EdgeDetectEffect, GlowEffect,
        GrayscaleEffect, GridShaderEffect, InvertEffect, MaskTransitionEffect, PixelateEffect,
        PointerSpotlightShaderEffect, ReactiveGridShaderEffect, SaturationEffect, ScanlineShaderEffect, SepiaEffect,
        SharpenEffect, SpotlightShaderEffect, TintEffect, WaterRippleShaderEffect,
    };
    use ferroui_base::media::effects::{CustomEffect, EffectImage, ImmutableCustomEffect};
    use ferroui_base::rendering::composition::effects::{pop_custom_effect_graph, push_custom_effect_graph};
    use ferroui_base::{Matrix, Point};

    /// The logical size of the scenes.
    const SIZE: i32 = 64;

    fn scene(context: &mut dyn IDrawingContextImpl) {
        let solid = |color: Color| ImmutableSolidColorBrush::new(color);
        let square = |x: f64, y: f64, w: f64, h: f64| RoundedRect::from_rect(Rect::new(x, y, w, h));
        context.push_render_options(aliased());
        context.draw_rectangle(Some(&solid(Colors::RED)), None, square(16.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let steel_blue = Color::from_rgb(48, 128, 192);
        context.draw_rectangle(Some(&solid(steel_blue)), None, square(32.0, 16.0, 14.0, 14.0), &BoxShadows::default());
        let orange = Color::from_argb(128, 255, 128, 0);
        context.draw_rectangle(Some(&solid(orange)), None, square(16.0, 32.0, 30.0, 14.0), &BoxShadows::default());
        context.pop_render_options();
    }

    /// The premultiplied RGBA pixels of a target of `side` by `side` pixels,
    /// read back once.
    fn pixels(target: &GraphiteTarget, side: i32) -> Vec<u8> {
        let snapshot = target.snapshot();
        let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
        let mut rgba = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                // `pixel` gives the colour un-premultiplied.
                let (r, g, b, a) = pixel(bitmap, x, y);
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                rgba.extend_from_slice(&[premultiply(r), premultiply(g), premultiply(b), a]);
            }
        }
        rgba
    }

    /// An image of `SIZE` by `SIZE` premultiplied RGBA pixels made by `pixel`.
    pub(super) fn image(pixel: impl Fn(i32, i32) -> [u8; 4]) -> EffectImage {
        let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                data.extend_from_slice(&pixel(x, y));
            }
        }
        let bitmap = ImmutableBitmap::from_pixels(
            PixelSize::new(SIZE, SIZE),
            Vector::new(96.0, 96.0),
            SIZE * 4,
            PixelFormat::RGBA8888,
            AlphaFormat::Premul,
            &data,
        )
        .unwrap();
        EffectImage::from_impl(std::sync::Arc::new(bitmap))
    }

    /// How an effect of the library is held to its CPU reference.
    #[derive(Clone, Copy)]
    enum Tolerance {
        /// Within the largest difference of a channel, and a mean of 0.75.
        Largest(u8),
        /// A program that moves the content: at most 1% of the pixels further
        /// than 4 levels, a mean within 1.5 (the texel a moved coordinate
        /// falls in can differ by the last bit of the GPU's `sin` and `exp` at
        /// the edge of a square).
        Moves,
    }

    /// Every effect of the library at values that draw something, with the
    /// tolerances of the tests at one device pixel per unit.
    fn library(pages: &(EffectImage, EffectImage, EffectImage)) -> Vec<(ImmutableCustomEffect, Tolerance)> {
        let (from, to, pattern) = pages;
        let mut ripple = WaterRippleShaderEffect { pointer_x: 0.5, is_pointer_over: true, ..WaterRippleShaderEffect::default() };
        ripple.spawn_ripple(Point::new(0.45, 0.55), 1.0);
        ripple.ripples[0].age = 0.35;
        vec![
            (ImmutableCustomEffect::new(TintEffect { color: Colors::TEAL, strength: 0.6 }), Tolerance::Largest(3)),
            (ImmutableCustomEffect::new(GrayscaleEffect { amount: 0.8 }), Tolerance::Largest(3)),
            (ImmutableCustomEffect::new(SepiaEffect { amount: 0.9 }), Tolerance::Largest(3)),
            (ImmutableCustomEffect::new(SaturationEffect { saturation: 1.7 }), Tolerance::Largest(3)),
            (
                ImmutableCustomEffect::new(BrightnessContrastEffect { brightness: 0.1, contrast: 1.4 }),
                Tolerance::Largest(3),
            ),
            (ImmutableCustomEffect::new(InvertEffect { amount: 1.0 }), Tolerance::Largest(3)),
            (
                ImmutableCustomEffect::new(GlowEffect { color: Colors::BLUE, blur_radius: 3.0, intensity: 0.8 }),
                Tolerance::Largest(14),
            ),
            (ImmutableCustomEffect::new(SharpenEffect { strength: 0.8 }), Tolerance::Largest(4)),
            (ImmutableCustomEffect::new(EdgeDetectEffect { strength: 1.0 }), Tolerance::Largest(4)),
            (ImmutableCustomEffect::new(PixelateEffect { cell_size: 6.0 }), Tolerance::Largest(3)),
            (ImmutableCustomEffect::new(ScanlineShaderEffect { spacing: 4.0, strength: 0.5 }), Tolerance::Largest(3)),
            (
                ImmutableCustomEffect::new(SpotlightShaderEffect {
                    center_x: 0.4,
                    center_y: 0.5,
                    radius: 0.5,
                    strength: 0.8,
                    color: Colors::ORANGE,
                }),
                Tolerance::Largest(4),
            ),
            (
                ImmutableCustomEffect::new(GridShaderEffect { cell_size: 8.0, strength: 0.6, ..GridShaderEffect::default() }),
                Tolerance::Largest(3),
            ),
            (
                ImmutableCustomEffect::new(DissolveTransitionEffect {
                    from_page: from.clone(),
                    to_page: to.clone(),
                    pattern: pattern.clone(),
                    progress: 0.45,
                    center_x: 0.3,
                    center_y: 0.6,
                    ..DissolveTransitionEffect::default()
                }),
                Tolerance::Largest(4),
            ),
            (
                ImmutableCustomEffect::new(MaskTransitionEffect {
                    to_page: to.clone(),
                    mask: pattern.clone(),
                    progress: 0.45,
                    softness: 0.2,
                }),
                Tolerance::Largest(4),
            ),
            (
                ImmutableCustomEffect::new(PointerSpotlightShaderEffect {
                    pointer_x: 0.45,
                    is_pointer_over: true,
                    radius: 0.4,
                    ..PointerSpotlightShaderEffect::default()
                }),
                Tolerance::Largest(4),
            ),
            (
                ImmutableCustomEffect::new(ReactiveGridShaderEffect {
                    is_pointer_over: true,
                    cell_size: 12.0,
                    strength: 0.8,
                    ..ReactiveGridShaderEffect::default()
                }),
                Tolerance::Largest(4),
            ),
            (ImmutableCustomEffect::new(ripple), Tolerance::Moves),
            (
                ImmutableCustomEffect::new(BurningFlameShaderEffect {
                    burn_amount: 0.9,
                    flame_phase: 1.4,
                    ignition_y: 0.6,
                    ..BurningFlameShaderEffect::default()
                }),
                Tolerance::Moves,
            ),
        ]
    }

    fn pages() -> (EffectImage, EffectImage, EffectImage) {
        (
            image(|x, y| [(x * 4) as u8, (y * 4) as u8, 200, 255]),
            image(|x, y| [40, (255 - x * 4) as u8, (y * 4) as u8, 255]),
            image(|x, y| {
                let level = ((x * 37 + y * 91 + (x * y) % 17) % 256) as u8;
                [level, level, level, 255]
            }),
        )
    }

    /// Draws `effect` around `content` over `bounds` as the render walk
    /// draws it: a graph effect as its graph, any other as an effect of the
    /// drawing context.
    fn draw_with(
        context: &mut dyn IDrawingContextImpl,
        effect: &ImmutableCustomEffect,
        bounds: Rect,
        content: impl FnOnce(&mut dyn IDrawingContextImpl),
    ) {
        if effect.has_graph() {
            assert!(push_custom_effect_graph(context, effect, bounds), "{effect}");
            content(context);
            assert!(pop_custom_effect_graph(context, effect, bounds), "{effect}");
        } else {
            context.as_drawing_context_impl_with_effects().expect("effects").push_effect(Some(bounds), effect);
            content(context);
            context.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
        }
    }

    /// Every effect of the library drawn by Graphite under a transform of
    /// scale 2 (two device pixels per unit, as on a display of 192 DPI),
    /// against its CPU reference at that scale applied to the scene drawn
    /// plain by Graphite at the same scale: the tolerances of one pixel per
    /// unit (`graphite_draws_the_library_effects_as_their_cpu_references`
    /// and the tests after it).
    #[test]
    fn graphite_draws_the_library_at_twice_the_scale_as_the_cpu_references() {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        let scale = 2;
        let side = SIZE * scale;
        let transform = Matrix::create_scale(f64::from(scale), f64::from(scale));
        let pages = pages();
        for (effect, tolerance) in library(&pages) {
            let plain = GraphiteTarget::with_side(&device, side, f64::from(scale));
            plain.draw(|context| {
                context.clear(Colors::TRANSPARENT);
                context.set_transform(transform);
                scene(context);
            });
            let mut expected = pixels(&plain, side);
            plain.dispose();
            assert!(effect.cpu_reference(&mut expected, side as usize, side as usize, f64::from(scale)), "{effect}");

            let target = GraphiteTarget::with_side(&device, side, f64::from(scale));
            target.draw(|context| {
                context.clear(Colors::TRANSPARENT);
                context.set_transform(transform);
                draw_with(context, &effect, Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE)), scene);
            });
            let actual = pixels(&target, side);
            target.dispose();
            let most = expected.iter().zip(&actual).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            let total: u64 = expected.iter().zip(&actual).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            let mean = total as f64 / expected.len() as f64;
            match tolerance {
                Tolerance::Largest(largest) => {
                    assert!(most <= largest && mean <= 0.75, "{effect} at 2x: largest difference {most}, mean {mean}");
                }
                Tolerance::Moves => {
                    let far = expected
                        .chunks_exact(4)
                        .zip(actual.chunks_exact(4))
                        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 4))
                        .count();
                    let allowed = (side * side / 100) as usize;
                    assert!(far <= allowed && mean <= 1.5, "{effect} at 2x: {far} pixels differ by more than 4, mean {mean}");
                }
            }
        }
    }

    /// Every effect of the library at the value it registers for the prewarm.
    pub(super) fn registered() -> Vec<ImmutableCustomEffect> {
        fn of<T: CustomEffect>() -> ImmutableCustomEffect {
            ImmutableCustomEffect::new(T::default())
        }
        vec![
            of::<TintEffect>(),
            of::<GrayscaleEffect>(),
            of::<SepiaEffect>(),
            of::<SaturationEffect>(),
            of::<BrightnessContrastEffect>(),
            of::<InvertEffect>(),
            of::<GlowEffect>(),
            of::<SharpenEffect>(),
            of::<EdgeDetectEffect>(),
            of::<PixelateEffect>(),
            of::<ScanlineShaderEffect>(),
            of::<SpotlightShaderEffect>(),
            of::<GridShaderEffect>(),
            of::<DissolveTransitionEffect>(),
            of::<MaskTransitionEffect>(),
            of::<PointerSpotlightShaderEffect>(),
            of::<ReactiveGridShaderEffect>(),
            of::<WaterRippleShaderEffect>(),
            of::<BurningFlameShaderEffect>(),
        ]
    }

    /// Draws the registered effects around an image, as a composition target prewarms them.
    pub(super) fn draw_registered(
        context: &mut dyn IDrawingContextImpl,
        registered: &[ImmutableCustomEffect],
        stand_in: &dyn IBitmapImpl,
        scaling: f64,
    ) {
        let area = Rect::new(32.0, 32.0, 64.0, 64.0);
        context.set_transform(Matrix::create_scale(scaling, scaling));
        for effect in registered {
            draw_with(context, effect, area, |context| {
                context.push_clip(area);
                context.draw_bitmap(
                    stand_in,
                    1.0,
                    Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE)),
                    Rect::new(area.x, area.y, f64::from(SIZE), f64::from(SIZE)),
                );
                context.pop_clip();
            });
        }
    }

    /// The prewarm of the custom effects by the render target of a window
    /// (`SkiaGpuRenderTarget::prewarm`, onto a recorder of its own): each
    /// type of the library drawn once at the value it registers for the
    /// prewarm (its default) around an image, at the scaling of the scene, as
    /// `ServerCompositionTarget::prewarm_effects` draws the registered
    /// effects. The prewarm compiles the program of every runtime shader of
    /// the library, so the next frame of the window, which draws the library
    /// at other values, compiles none; nothing of the prewarm is presented.
    #[test]
    fn a_graphite_render_target_prewarms_the_library_ahead_of_the_frame_that_shows_it() {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        let (side, scaling) = (128, 2.0);
        let size = PixelSize::new(side, side);
        // SAFETY: the device handle is valid for the lifetime of `device`.
        let texture = unsafe { create_texture(device.device, side as usize, side as usize) };
        assert!(!texture.is_null());
        let presented = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let surface: std::sync::Arc<dyn IPlatformRenderSurface> =
            std::sync::Arc::new(TextureSurface { texture: texture as usize, size, presented: presented.clone(), waits: Waits::default() });
        let context = ferroui_skia_core::SkiaContext::new(Some(super::super::SkiaMetalGpu::new(device.clone(), None, None)));
        let render_target = context.create_render_target(std::slice::from_ref(&surface));
        let scene_info = RenderTargetSceneInfo::new(size, scaling, CompositionTransparencyLevel::None);

        // The first two frames: the second prewarms the programs of the
        // drawing context itself (`prewarm_runtime_effects`).
        for _ in 0..2 {
            let (mut frame, _) = render_target.create_drawing_context(&scene_info);
            frame.clear(Colors::WHITE);
            frame.dispose();
        }
        assert_eq!(2, presented.load(std::sync::atomic::Ordering::SeqCst));

        // The prewarm, as the composition target draws it after a frame.
        let before = ferroui_skia_core::__internal::runtime_effect_compilation_count();
        let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
        let stand_in_bitmap = stand_in.bitmap().expect("the image of the stand-in");
        let registered = registered();
        let prewarm_scene = RenderTargetSceneInfo::new(PixelSize::new(256, 256), scaling, CompositionTransparencyLevel::None);
        let prewarmed = prewarm_when_nothing_compiles(&*render_target, &prewarm_scene, &mut |context| {
            draw_registered(context, &registered, &*stand_in_bitmap, scaling);
        });
        assert!(prewarmed, "a Graphite render target prewarms");
        assert_eq!(2, presented.load(std::sync::atomic::Ordering::SeqCst), "a prewarm presents nothing");
        let compiled = ferroui_skia_core::__internal::runtime_effect_compilation_count();
        let shaders = registered.iter().filter(|effect| effect.has_shader()).count() as u64;
        assert_eq!(10, shaders, "the runtime shaders of the library");
        assert!(compiled - before >= shaders, "the prewarm compiled {} programs", compiled - before);

        // The frame that shows the library compiles nothing.
        let pages = pages();
        let (mut frame, _) = render_target.create_drawing_context(&scene_info);
        frame.clear(Colors::WHITE);
        frame.set_transform(Matrix::create_scale(scaling, scaling));
        for (effect, _) in library(&pages) {
            draw_with(&mut *frame, &effect, Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE)), scene);
        }
        frame.dispose();
        assert_eq!(compiled, ferroui_skia_core::__internal::runtime_effect_compilation_count(), "the frame compiled a program");
        for effect in &registered {
            assert_eq!(0, ferroui_skia_core::__internal::custom_shader_failure_reports(effect.name()), "{effect}");
        }

        render_target.dispose();
        context.dispose();
        // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no
        // longer references the texture.
        unsafe { send(texture, sel(b"release\0")) };
    }
}

mod device_work;
mod effects_while_compiling;
mod pipelined_frames;
#[cfg(target_os = "macos")]
mod window_histories_tests;
// What `held_scenes` draws text with (`super::GlyphRunImpl`).
use ferroui_skia_core::GlyphRunImpl;
/// The random scenes of the core's own tests.
#[path = "../../FerroUI.Skia.Core/unit_tests/held_scenes.rs"]
mod held_scenes;

/// Not from the reference: the thread pool of Graphite's pipeline compiles
/// (desktop-performance.md, section 9.81).
#[test]
fn the_pipeline_threads_follow_the_cores_and_the_environment() {
    use super::skia_metal_gpu::pipeline_threads;
    assert_eq!(pipeline_threads(None, 1), 1);
    assert_eq!(pipeline_threads(None, 4), 4);
    assert_eq!(pipeline_threads(None, 11), 8, "eight at most");
    assert_eq!(pipeline_threads(Some("0"), 11), 0, "none when asked: Graphite compiles on the thread that snaps");
    assert_eq!(pipeline_threads(Some(" 3 "), 11), 3);
    assert_eq!(pipeline_threads(Some("many"), 11), 8, "what is no number asks for nothing");
    assert_eq!(pipeline_threads(Some("-2"), 11), 0);
}

/// The contexts of this file are made with the pool, so every test here that draws and reads
/// its pixels back draws with pipelines compiled on it.
#[test]
fn the_process_has_a_pipeline_pool_unless_the_environment_asks_for_none() {
    use super::skia_metal_gpu::pipeline_executor_for_tests;
    assert!(pipeline_executor_for_tests(), "the process has a pool unless the environment asks for none");
}

/// The table of shader libraries this crate carries is made of the texts Skia writes today: the
/// pipelines of the record of ordinary drawing find theirs in it. When they do not, the table
/// was made with another Skia and is made again (`scripts/perf/metal-libraries.py`; with
/// `FERROUI_METAL_LIBRARY_RECORD=<folder>` this test, run alone, writes the texts of the record).
#[test]
fn the_libraries_of_ordinary_drawing_are_found_by_the_pipelines_of_the_record() {
    use crate::graphite::pipeline_record::{ordinary_record, precompile};
    use crate::metal_libraries::{counts, found_keys, ordinary_table, parse};
    use skia_safe::gpu::graphite::mtl::{context_factory, BackendContext};
    use std::time::{Duration, Instant};

    /// The shader texts the pipelines of the record compile (what a recording run of this test
    /// writes).
    const TEXTS_OF_THE_RECORD: usize = 35;

    let (Some(table), Some(record)) = (ordinary_table(), ordinary_record()) else { return };
    let recording = std::env::var_os("FERROUI_METAL_LIBRARY_RECORD").is_some();
    let libraries: Vec<u64> = parse(table).into_iter().map(|(key, _)| key).collect();
    assert!(libraries.len() >= TEXTS_OF_THE_RECORD, "{} libraries", libraries.len());
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device");
        return;
    };
    assert!(super::shader_libraries::install(device.device as _), "the table is in front of the device");
    // SAFETY: the device and the queue are valid for the life of `device`, which outlives the
    // context.
    let backend_context = unsafe { BackendContext::new(device.device as _, device.queue as _) };
    let gate = crate::graphite::pipeline_gate::ContextGate::default();
    let options = super::skia_metal_gpu::ordered_recordings_options(
        crate::graphite::default_graphite_gpu_budget(None),
        gate.get(),
    );
    let mut context = context_factory::make_metal(&backend_context, &options).expect("a context");
    let thread = precompile(&mut context, vec![std::borrow::Cow::Borrowed(record)]).expect("a thread");
    assert!(thread.join().expect("the thread ends") > 0);

    // The pipelines are made on the pool of the context after the thread has handed them over.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut quiet_since = (counts(), Instant::now());
    loop {
        let found = found_keys().lock().expect("the keys").clone();
        let found = libraries.iter().filter(|key| found.contains(key)).count();
        let now = counts();
        if now != quiet_since.0 {
            quiet_since = (now, Instant::now());
        }
        // Recording: until the device has been given no text for a while.
        let done =
            if recording { quiet_since.1.elapsed() > Duration::from_secs(3) } else { found >= TEXTS_OF_THE_RECORD };
        if done {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the pipelines of the record found {found} of their {TEXTS_OF_THE_RECORD} libraries in the table"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(context);
}

/// The record of ordinary drawing this crate carries is a record, and where it is used (macOS on
/// Apple silicon) the device takes every key of it: a key Skia refused would be a record made
/// with another Skia or on another kind of device (desktop-performance.md, section 9.83).
#[test]
fn the_record_of_ordinary_drawing_is_taken_whole_where_it_is_used() {
    use crate::graphite::pipeline_record::{keys, ordinary_record, precompile};
    use skia_safe::gpu::graphite::mtl::{context_factory, BackendContext};

    let Some(record) = ordinary_record() else { return };
    let count = keys(record).expect("a record").len();
    assert!(count > 0);
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device");
        return;
    };
    // SAFETY: the device and the queue are valid for the life of `device`, which outlives the
    // context.
    let backend_context = unsafe { BackendContext::new(device.device as _, device.queue as _) };
    // The options of the contexts of the windows.
    let gate = crate::graphite::pipeline_gate::ContextGate::default();
    let options = super::skia_metal_gpu::ordered_recordings_options(
        crate::graphite::default_graphite_gpu_budget(None),
        gate.get(),
    );
    let mut context = context_factory::make_metal(&backend_context, &options).expect("a context");
    let refused: Vec<usize> = keys(record)
        .expect("a record")
        .iter()
        .enumerate()
        .filter(|(_, key)| {
            let mut one = b"FPR1".to_vec();
            one.extend((key.len() as u32).to_le_bytes());
            one.extend(key.iter());
            let thread = precompile(&mut context, vec![std::borrow::Cow::Owned(one)]).expect("a thread");
            thread.join().expect("the thread ends") == 0
        })
        .map(|(index, _)| index)
        .collect();
    assert_eq!(refused, Vec::<usize>::new(), "keys of the record of {count} the device refused");
    drop(context);
}

#[test]
fn graphite_evicts_disposed_image_on_next_flush_and_trim_memory() {
    use ferroui_base::platform::MemoryTrimLevel;

    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let immutable = two_tone_bitmap();
    let source = Rect::new(0.0, 0.0, 4.0, 4.0);
    target.draw(|context| context.draw_bitmap(&*immutable, 1.0, source, Rect::new(0.0, 0.0, 2.0, 2.0)));
    assert_eq!(1, target.gr_context.uploaded_image_count());

    // Even well after the periodic sweep interval without uploads, disposing the bitmap must
    // evict its Graphite upload on the very first flush via the deterministic retirement log.
    for _ in 0..=crate::graphite::UPLOADED_IMAGE_SWEEP_INTERVAL + 2 {
        target.gr_context.flush();
    }
    immutable.dispose();
    target.gr_context.flush();
    assert_eq!(0, target.gr_context.uploaded_image_count(), "disposed bitmap must be evicted on the very next flush");

    // Trim memory at Background must drop retained uploads immediately.
    let bmp2 = two_tone_bitmap();
    target.draw(|context| context.draw_bitmap(&*bmp2, 1.0, source, Rect::new(0.0, 0.0, 4.0, 4.0)));
    assert_eq!(1, target.gr_context.uploaded_image_count());
    target.gr_context.trim_memory(MemoryTrimLevel::Background);
    assert_eq!(0, target.gr_context.uploaded_image_count());
    bmp2.dispose();
    target.dispose();
}

#[test]
fn real_io_surface_is_imported_drawn_and_retired_on_metal_gpu() {
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
        KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::{
        frames::*, CompositionGpuImportedImageSynchronizationCapabilities,
    };
    use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
    use ferroui_skia_core::try_get_drawable_bitmap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[link(name = "IOSurface", kind = "framework")]
    extern "C" {
        static kIOSurfaceWidth: *const c_void;
        static kIOSurfaceHeight: *const c_void;
        static kIOSurfaceBytesPerElement: *const c_void;
        static kIOSurfaceBytesPerRow: *const c_void;
        static kIOSurfacePixelFormat: *const c_void;
        fn IOSurfaceCreate(properties: *const c_void) -> *mut c_void;
        fn IOSurfaceGetAllocSize(buffer: *mut c_void) -> usize;
        fn IOSurfaceLock(buffer: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(buffer: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
        fn IOSurfaceGetBytesPerRow(buffer: *mut c_void) -> usize;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFNumberCreate(allocator: *const c_void, the_type: isize, value_ptr: *const c_void) -> *const c_void;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    struct OwnedIoSurface {
        ptr: *mut c_void,
        drops: Arc<AtomicUsize>,
    }
    // SAFETY: IOSurfaceRef is thread-safe and released once via CFRelease.
    unsafe impl Send for OwnedIoSurface {}
    unsafe impl Sync for OwnedIoSurface {}
    impl Drop for OwnedIoSurface {
        fn drop(&mut self) {
            unsafe { CFRelease(self.ptr) };
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct RealIoSurfaceTexture {
        texture: Id,
        width: i32,
        height: i32,
    }
    impl IMetalExternalTexture for RealIoSurfaceTexture {
        fn width(&self) -> i32 {
            self.width
        }
        fn height(&self) -> i32 {
            self.height
        }
        fn samples(&self) -> i32 {
            1
        }
        fn handle(&self) -> *mut c_void {
            self.texture
        }
        fn dispose(&self) {}
    }
    impl Drop for RealIoSurfaceTexture {
        fn drop(&mut self) {
            unsafe {
                let release: unsafe extern "C" fn(Id, Sel) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.texture, sel(b"release\0"));
            }
        }
    }

    struct RealIoSurfaceFeature {
        device: Id,
        luid: Vec<u8>,
    }
    impl IMetalExternalObjectsFeature for RealIoSurfaceFeature {
        fn supported_image_handle_types(&self) -> Vec<String> {
            vec![KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF.into()]
        }
        fn supported_semaphore_types(&self) -> Vec<String> {
            vec![]
        }
        fn device_luid(&self) -> Option<Vec<u8>> {
            Some(self.luid.clone())
        }
        fn get_synchronization_capabilities(&self, _: &str) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
        }
        fn import_image(
            &self,
            handle: Rc<dyn IPlatformHandle>,
            properties: PlatformGraphicsExternalImageProperties,
        ) -> Rc<dyn IMetalExternalTexture> {
            assert_eq!(
                handle.handle_descriptor(),
                Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF)
            );
            assert_ne!(handle.handle(), 0);
            let pixel_format: usize = match properties.format {
                PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => 80, // MTLPixelFormatBGRA8Unorm
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => 70, // MTLPixelFormatRGBA8Unorm
            };
            let tex = unsafe {
                let class = objc_getClass(b"MTLTextureDescriptor\0".as_ptr() as *const c_char);
                let make: unsafe extern "C" fn(Id, Sel, usize, usize, usize, bool) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let desc = make(
                    class,
                    sel(b"texture2DDescriptorWithPixelFormat:width:height:mipmapped:\0"),
                    pixel_format,
                    properties.width as usize,
                    properties.height as usize,
                    false,
                );
                let set_usage: unsafe extern "C" fn(Id, Sel, usize) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_usage(desc, sel(b"setUsage:\0"), 0x1); // MTLTextureUsageShaderRead
                let new_from_surf: unsafe extern "C" fn(Id, Sel, Id, *mut c_void, usize) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                new_from_surf(
                    self.device,
                    sel(b"newTextureWithDescriptor:iosurface:plane:\0"),
                    desc,
                    handle.handle() as *mut c_void,
                    0,
                )
            };
            assert!(!tex.is_null(), "Metal device failed to import real IOSurfaceRef");
            Rc::new(RealIoSurfaceTexture { texture: tex, width: properties.width, height: properties.height })
        }
        fn import_shared_event(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn IMetalSharedEvent> {
            unreachable!()
        }
        fn submit_wait(&self, _: &dyn IMetalSharedEvent, _: u64) {
            unreachable!()
        }
        fn submit_signal(&self, _: &dyn IMetalSharedEvent, _: u64) {
            unreachable!()
        }
    }

    struct RealIoSurfaceDevice {
        inner: Rc<TestMetalDevice>,
        external: Rc<RealIoSurfaceFeature>,
    }
    impl IOptionalFeatureProvider for RealIoSurfaceDevice {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IMetalExternalObjectsFeature>() {
                let f: Rc<dyn IMetalExternalObjectsFeature> = self.external.clone();
                return Some(Rc::new(f));
            }
            None
        }
    }
    impl IPlatformGraphicsContext for RealIoSurfaceDevice {
        fn is_lost(&self) -> bool {
            false
        }
        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }
    impl IMetalDevice for RealIoSurfaceDevice {
        fn device(&self) -> *mut c_void {
            self.inner.device
        }
        fn command_queue(&self) -> *mut c_void {
            self.inner.queue
        }
    }

    let Some(metal) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let registry_id: u64 = unsafe {
        let get_id: unsafe extern "C" fn(Id, Sel) -> u64 =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        get_id(metal.device, sel(b"registryID\0"))
    };
    let luid = registry_id.to_be_bytes().to_vec();
    let device = Rc::new(RealIoSurfaceDevice {
        inner: metal.clone(),
        external: Rc::new(RealIoSurfaceFeature { device: metal.device, luid: luid.clone() }),
    });
    let gpu = super::SkiaMetalGpu::new(device, None, None);
    let gr = gpu.gr_context();
    let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
    let feature = context
        .public_features()
        .get(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        .and_then(|f| f.downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>())
        .cloned()
        .expect("Graphite Metal external objects feature");
    assert_eq!(feature.supported_image_handle_types(), vec!["IOSurfaceRef"]);
    assert_eq!(feature.device_luid(), Some(luid.clone()));

    let (w, h) = (16i32, 16i32);
    let bpr = w * 4;
    let bpe = 4i32;
    let fourcc = u32::from_be_bytes(*b"BGRA") as i32;
    let surf_ptr = unsafe {
        const CF_SINT32: isize = 3;
        let keys = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfaceBytesPerRow, kIOSurfacePixelFormat];
        let nums = [
            CFNumberCreate(std::ptr::null(), CF_SINT32, (&w as *const i32).cast()),
            CFNumberCreate(std::ptr::null(), CF_SINT32, (&h as *const i32).cast()),
            CFNumberCreate(std::ptr::null(), CF_SINT32, (&bpe as *const i32).cast()),
            CFNumberCreate(std::ptr::null(), CF_SINT32, (&bpr as *const i32).cast()),
            CFNumberCreate(std::ptr::null(), CF_SINT32, (&fourcc as *const i32).cast()),
        ];
        let dict = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            nums.as_ptr(),
            keys.len() as isize,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        let surf = IOSurfaceCreate(dict);
        CFRelease(dict);
        for n in nums {
            CFRelease(n);
        }
        assert!(!surf.is_null(), "IOSurfaceCreate failed");
        IOSurfaceLock(surf, 0, std::ptr::null_mut());
        let base = IOSurfaceGetBaseAddress(surf) as *mut u8;
        let pitch = IOSurfaceGetBytesPerRow(surf);
        for y in 0..(h as usize) {
            for x in 0..(w as usize) {
                let off = y * pitch + x * 4;
                *base.add(off) = 200;     // B
                *base.add(off + 1) = 100; // G
                *base.add(off + 2) = 50;  // R
                *base.add(off + 3) = 255; // A
            }
        }
        IOSurfaceUnlock(surf, 0, std::ptr::null_mut());
        surf
    };
    let alloc_size = unsafe { IOSurfaceGetAllocSize(surf_ptr) } as u64;
    let drops = Arc::new(AtomicUsize::new(0));
    let budget = FrameBudget::new(FrameBudgetLimits::default());
    let frame = budget
        .lease(
            FrameMetadata {
                identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                width: w as u32,
                height: h as u32,
                visible: FrameRegion { x: 0, y: 0, width: w as u32, height: h as u32 },
                format: FrameFormat::Bgra8,
                color: FrameColor::Srgb,
                alpha: FrameAlpha::Opaque,
                rotation: FrameRotation::None,
                mirrored: false,
                top_left_origin: true,
                timestamp: Duration::ZERO,
                device: Some(DeviceIdentity::Luid(luid)),
                device_generation: feature.shared_context_generation(),
                planes: vec![FramePlane { offset: 0, stride: (w * 4) as u64, length: (w * h * 4) as u64 }],
                retained_bytes: alloc_size.max((w * h * 4) as u64),
            },
            OwnedIoSurface { ptr: surf_ptr, drops: drops.clone() },
        )
        .unwrap();
    let counters = frame.counters();

    let t0 = Instant::now();
    let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
        surf_ptr as isize,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF),
        frame.clone(),
    ));
    let imported = feature.import_image(
        handle,
        PlatformGraphicsExternalImageProperties {
            width: w,
            height: h,
            format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            memory_size: alloc_size,
            memory_offset: 0,
            top_left_origin: true,
            vulkan_properties: None,
            dma_buf_properties: None,
        },
    );
    let bitmap = imported.acquire_shared_bitmap(frame.clone()).expect("acquire real IOSurface bitmap");
    let info = skia_safe::ImageInfo::new((w, h), ColorType::RGBA8888, skia_safe::AlphaType::Premul, None);
    let mut output = gr.create_surface(&info, &skia_safe::SurfaceProps::default()).unwrap();
    output.canvas().clear(skia_safe::Color::BLACK);
    try_get_drawable_bitmap(&*bitmap).unwrap().draw(
        Some(&*gr),
        output.canvas(),
        &skia_safe::Rect::from_wh(w as f32, h as f32),
        &skia_safe::Rect::from_wh(w as f32, h as f32),
        skia_safe::SamplingOptions::default(),
        &skia_safe::Paint::default(),
    );
    gr.flush();
    let elapsed_us = t0.elapsed().as_micros();
    eprintln!("skia-graphite real IOSurfaceRef import+draw+flush: {elapsed_us} us");

    let raster = gr.snapshot_to_raster(&mut output).unwrap();
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    assert!(raster.read_pixels(&info, &mut pixels, (w * 4) as usize, (0, 0), skia_safe::image::CachingHint::Disallow));
    assert_eq!(&pixels[0..4], &[50, 100, 200, 255], "RGBA pixel readback must match BGRA IOSurface");

    let snap = counters.snapshot();
    assert_eq!(1, snap.gpu_imports);
    assert_eq!(0, snap.preview.attempts);

    bitmap.dispose();
    drop(bitmap);
    imported.dispose();
    drop(imported);
    drop(frame);
    let deadline = Instant::now() + Duration::from_secs(5);
    while drops.load(Ordering::SeqCst) == 0 || budget.usage().frames > 0 {
        assert!(Instant::now() < deadline, "real IOSurface lease did not retire after Graphite GPU completion");
        std::thread::yield_now();
    }
    assert_eq!(0, budget.usage().frames);
    drop(feature);
    context.dispose();
}

// 3D scenes on Graphite (#608, step D5)
// ---------------------------------------------------------------------------

#[cfg(feature = "media3d")]
#[path = "scene3d_tests.rs"]
mod scene3d;
