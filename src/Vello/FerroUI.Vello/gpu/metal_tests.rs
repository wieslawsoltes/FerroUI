//! The path of a window without a window: a Metal device and a command
//! queue as a platform hands them out, and a render target whose sessions
//! give a texture of that device that is not on screen, as the session of
//! a top-level gives the texture of a drawable. Frames are drawn through
//! the render interface, the backend context, the render target and the
//! drawing context, and the texture is read back.
//!
//! Skipped with a message on a machine without a Metal device.

use super::*;
use crate::{PlatformRenderInterface, VelloOptions};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{BoxShadows, Color, Colors};
use ferroui_base::platform::surfaces::IPlatformRenderSurfaceRenderTarget;
use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformRenderInterface};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::CompositionTransparencyLevel;
use ferroui_base::{Matrix, PixelSize, Rect, RoundedRect};
use ferroui_metal::IMetalPlatformSurfaceRenderingSession;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLStorageMode, MTLTextureDescriptor, MTLTextureUsage};
use std::any::{Any, TypeId};
use std::cell::Cell;

/// One test of this file at a time: each makes its device the one scenes
/// are drawn into memory with.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A Metal device and its queue, as the platform's graphics context. The
/// queue is made without a number, so it holds 64 command buffers that are
/// not complete: the contract allows any queue, and a host may hand out
/// such a one.
struct TestMetalDevice {
    weak_self: std::rc::Weak<TestMetalDevice>,
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    /// The external objects feature of the device, when a test gives it one.
    external: RefCell<Option<Rc<dyn ferroui_metal::IMetalExternalObjectsFeature>>>,
}

impl TestMetalDevice {
    fn new(test: &str) -> Option<Rc<Self>> {
        let Some(device) = MTLCreateSystemDefaultDevice() else {
            println!("skipped: no adapter ({test}): the system has no Metal device");
            return None;
        };
        let queue = device.newCommandQueue()?;
        Some(Rc::new_cyclic(|weak_self| Self { weak_self: weak_self.clone(), device, queue, external: RefCell::new(None) }))
    }
}

struct Nothing;

impl IDisposable for Nothing {
    fn dispose(&self) {}
}

impl IOptionalFeatureProvider for TestMetalDevice {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IMetalDevice>() {
            let this: Rc<dyn IMetalDevice> = self.weak_self.upgrade()?;
            return Some(Rc::new(this));
        }
        if feature_type == TypeId::of::<dyn ferroui_metal::IMetalExternalObjectsFeature>() {
            let feature = self.external.borrow().clone()?;
            return Some(Rc::new(feature));
        }
        None
    }
}

impl IPlatformGraphicsContext for TestMetalDevice {
    fn is_lost(&self) -> bool {
        false
    }

    fn ensure_current(&self) -> Rc<dyn IDisposable> {
        Rc::new(Nothing)
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IMetalDevice for TestMetalDevice {
    fn device(&self) -> *mut c_void {
        Retained::as_ptr(&self.device).cast_mut().cast()
    }

    fn command_queue(&self) -> *mut c_void {
        Retained::as_ptr(&self.queue).cast_mut().cast()
    }
}

/// A render target whose sessions render to a texture that is not on
/// screen, of the size and scaling the test sets: a new texture when the
/// size changed, as a layer gives drawables of its new size.
struct TestRenderTarget {
    device: Rc<TestMetalDevice>,
    size: Cell<PixelSize>,
    scaling: Cell<f64>,
    texture: RefCell<Option<Retained<ProtocolObject<dyn MTLTexture>>>>,
    sessions_begun: Cell<u32>,
    sessions_presented: Rc<Cell<u32>>,
}

impl TestRenderTarget {
    fn new(device: Rc<TestMetalDevice>, size: PixelSize, scaling: f64) -> Rc<Self> {
        Rc::new(Self {
            device,
            size: Cell::new(size),
            scaling: Cell::new(scaling),
            texture: RefCell::new(None),
            sessions_begun: Cell::new(0),
            sessions_presented: Rc::new(Cell::new(0)),
        })
    }

    fn texture(&self) -> Retained<ProtocolObject<dyn MTLTexture>> {
        let size = self.size.get();
        let mut texture = self.texture.borrow_mut();

        let fits = texture
            .as_ref()
            .is_some_and(|texture| texture.width() == size.width as usize && texture.height() == size.height as usize);
        if !fits {
            // SAFETY: a descriptor of a texture of two dimensions in a
            // format and of a size that Metal has.
            let descriptor = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::BGRA8Unorm,
                    size.width as usize,
                    size.height as usize,
                    false,
                )
            };
            descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            descriptor.setStorageMode(MTLStorageMode::Private);
            *texture = self.device.device.newTextureWithDescriptor(&descriptor);
        }

        texture.clone().unwrap_or_else(|| panic!("The Metal device made no texture"))
    }
}

impl IPlatformRenderSurfaceRenderTarget for TestRenderTarget {}

impl IMetalPlatformSurfaceRenderTarget for TestRenderTarget {
    fn begin_rendering(&self) -> Rc<dyn IMetalPlatformSurfaceRenderingSession> {
        self.sessions_begun.set(self.sessions_begun.get() + 1);
        Rc::new(TestSession {
            texture: self.texture(),
            size: self.size.get(),
            scaling: self.scaling.get(),
            presented: self.sessions_presented.clone(),
        })
    }

    fn dispose(&self) {
        self.texture.borrow_mut().take();
    }
}

struct TestSession {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    size: PixelSize,
    scaling: f64,
    presented: Rc<Cell<u32>>,
}

impl IMetalPlatformSurfaceRenderingSession for TestSession {
    fn texture(&self) -> *mut c_void {
        Retained::as_ptr(&self.texture).cast_mut().cast()
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn is_y_flipped(&self) -> bool {
        false
    }

    fn dispose(&self) {
        self.presented.set(self.presented.get() + 1);
    }
}

/// The backend with a window drawn in one mode, on the test device.
struct Window {
    gpu: Rc<VelloMetalGpu>,
    platform_target: Rc<TestRenderTarget>,
    render_target: Rc<dyn IRenderTarget>,
}

impl Window {
    fn new(device: &Rc<TestMetalDevice>, mode: VelloRenderingMode, size: PixelSize, scaling: f64) -> Self {
        // The context, as the compositor makes it from the graphics context
        // of the platform.
        let interface = PlatformRenderInterface::new(VelloOptions::with_rendering_mode(mode));
        let graphics_context: Rc<dyn IPlatformGraphicsContext> = device.clone();
        let context = interface.create_backend_context(Some(graphics_context));
        assert!(!context.is_lost());

        // The render target, as the context makes it for a Metal surface;
        // the surface of a top-level needs a top-level, so the target of
        // the platform is given directly.
        let gpu = VelloMetalGpu::new(device.clone()).unwrap();
        let platform_target = TestRenderTarget::new(device.clone(), size, scaling);
        let render_target: Rc<dyn IRenderTarget> =
            Rc::new(VelloMetalRenderTarget::new(gpu.clone(), platform_target.clone(), vec![mode]));

        Self { gpu, platform_target, render_target }
    }

    /// Draws a frame: white, and a blue rectangle in logical units.
    fn draw_frame(&self, frame: u32) {
        let (size, scaling) = (self.platform_target.size.get(), self.platform_target.scaling.get());
        let scene_info = RenderTargetSceneInfo::new(size, scaling, CompositionTransparencyLevel::None);
        let (mut context, _) = self.render_target.create_drawing_context(&scene_info);

        context.clear(Colors::WHITE);
        context.set_transform(Matrix::create_scale(scaling, scaling));
        context.draw_rectangle(
            Some(&ImmutableSolidColorBrush::new(Color::from_argb(255, 0, 0, 200))),
            None,
            RoundedRect::from_rect(Rect::new(10.0 + f64::from(frame), 10.0, 20.0, 20.0)),
            &BoxShadows::default(),
        );
        context.dispose();
    }

    /// The pixels of the texture the frames were drawn to, as RGBA.
    fn read_back(&self) -> (PixelSize, Vec<u8>) {
        let size = self.platform_target.size.get();
        let texture = self.platform_target.texture();
        let wrapped = self.gpu.wrap_texture(Retained::as_ptr(&texture).cast_mut().cast()).unwrap();
        assert_eq!(wgpu::TextureFormat::Bgra8Unorm, wrapped.format());

        let mut pixels = vec![0u8; size.width as usize * size.height as usize * 4];
        assert!(self.gpu.device.read_texture(&wrapped, &mut pixels));
        pixels.chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
        (size, pixels)
    }
}

fn pixel(size: PixelSize, pixels: &[u8], x: i32, y: i32) -> [u8; 4] {
    let index = (y * size.width + x) as usize * 4;
    [pixels[index], pixels[index + 1], pixels[index + 2], pixels[index + 3]]
}

fn window_modes(device: &VelloWgpuDevice) -> Vec<VelloRenderingMode> {
    let mut modes = vec![VelloRenderingMode::Cpu];
    if cfg!(feature = "hybrid") {
        modes.push(VelloRenderingMode::Hybrid);
    }
    if cfg!(feature = "gpu") && device.supports_compute() {
        modes.push(VelloRenderingMode::Gpu);
    }
    modes
}

#[test]
fn the_device_of_the_platform_becomes_the_device_of_the_modes() {
    let Some(device) = TestMetalDevice::new("the_device_of_the_platform_becomes_the_device_of_the_modes") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let gpu = VelloMetalGpu::new(device.clone()).unwrap();

    let info = gpu.device().adapter_info();
    println!("adapter of the platform device: {} ({:?})", info.name, info.backend);
    assert_eq!(wgpu::Backend::Metal, info.backend);
    assert!(!gpu.device().is_lost());

    // It draws with a command queue of its own, not with the queue of the
    // platform, whose capacity the contract does not give: this one holds
    // the 64 command buffers of a queue made without a number, fewer than a
    // frame of many layers needs (`a_frame_of_many_render_passes_is_drawn`).
    let platform_queue = Retained::as_ptr(&device.queue);
    assert!(gpu.platform_queue.as_ref().is_some_and(|queue| std::ptr::eq(Retained::as_ptr(queue), platform_queue)));
    assert!(!std::ptr::eq(Retained::as_ptr(&gpu.queue), platform_queue));

    // The device draws: the scenes that are drawn into memory by a GPU mode
    // are drawn on the device of the platform from now on.
    assert!(Arc::ptr_eq(gpu.device(), &VelloWgpuDevice::shared().unwrap()));
    let texture = gpu.device().create_rgba_texture(2, 2, wgpu::TextureUsages::COPY_DST);
    let mut pixels = vec![0u8; 16];
    assert!(gpu.device().read_texture(&texture, &mut pixels));

    // A graphics context that is no Metal device is refused.
    assert!(gpu.platform_graphics_context().as_any().is::<TestMetalDevice>());
}

#[test]
fn frames_are_drawn_into_the_texture_of_each_session_in_every_mode() {
    let Some(device) = TestMetalDevice::new("frames_are_drawn_into_the_texture_of_each_session_in_every_mode") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let probe = VelloMetalGpu::new(device.clone()).unwrap();

    for mode in window_modes(probe.device()) {
        let window = Window::new(&device, mode, PixelSize::new(200, 120), 2.0);

        for frame in 0..3 {
            window.draw_frame(frame);
        }
        assert_eq!(3, window.platform_target.sessions_begun.get(), "{mode:?}");
        assert_eq!(3, window.platform_target.sessions_presented.get(), "{mode:?}: every session is disposed, which presents");

        // The last frame: the rectangle at 12, 10 of 20 by 20 logical units
        // is at 24, 20 of 40 by 40 pixels at a scaling of two.
        let (size, pixels) = window.read_back();
        assert_eq!([0, 0, 200, 255], pixel(size, &pixels, 44, 40), "{mode:?}");
        assert_eq!([0, 0, 200, 255], pixel(size, &pixels, 25, 21), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 22, 40), "{mode:?}: a frame replaces the frame before");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 66, 40), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 199, 119), "{mode:?}");
        println!("{mode:?}: 3 frames of 200x120 pixels at a scaling of 2 drawn into the texture of the session and read back");
    }
}

#[test]
fn a_resized_surface_and_a_changed_scaling_are_followed_frame_by_frame() {
    let Some(device) = TestMetalDevice::new("a_resized_surface_and_a_changed_scaling_are_followed_frame_by_frame") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let probe = VelloMetalGpu::new(device.clone()).unwrap();

    for mode in window_modes(probe.device()) {
        let window = Window::new(&device, mode, PixelSize::new(64, 64), 1.0);
        window.draw_frame(0);
        let (size, pixels) = window.read_back();
        assert_eq!([0, 0, 200, 255], pixel(size, &pixels, 20, 20), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 40, 40), "{mode:?}");

        // Larger, at another scaling: the next session has a new texture.
        window.platform_target.size.set(PixelSize::new(301, 157));
        window.platform_target.scaling.set(1.5);
        window.draw_frame(0);
        let (size, pixels) = window.read_back();
        assert_eq!(PixelSize::new(301, 157), size);
        // 10 to 30 logical units are 15 to 45 pixels.
        assert_eq!([0, 0, 200, 255], pixel(size, &pixels, 40, 40), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 50, 40), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 300, 156), "{mode:?}");

        // Smaller again.
        window.platform_target.size.set(PixelSize::new(32, 48));
        window.platform_target.scaling.set(1.0);
        window.draw_frame(0);
        let (size, pixels) = window.read_back();
        assert_eq!(PixelSize::new(32, 48), size);
        assert_eq!([0, 0, 200, 255], pixel(size, &pixels, 20, 20), "{mode:?}");
        assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 5, 40), "{mode:?}");

        window.render_target.dispose();
        assert_eq!(PlatformRenderTargetState::DISPOSED, window.render_target.platform_render_target_state());
    }
}

#[test]
fn a_lost_device_is_reported_by_the_context_and_the_render_target() {
    let Some(device) = TestMetalDevice::new("a_lost_device_is_reported_by_the_context_and_the_render_target") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let gpu = VelloMetalGpu::new(device.clone()).unwrap();
    let context = crate::VelloContext::with_gpu(gpu.clone(), vec![VelloRenderingMode::Cpu]);
    let platform_target = TestRenderTarget::new(device.clone(), PixelSize::new(8, 8), 1.0);
    let render_target = VelloMetalRenderTarget::new(gpu.clone(), platform_target, vec![VelloRenderingMode::Cpu]);

    use ferroui_base::platform::IPlatformRenderInterfaceContext;
    assert!(!context.is_lost());
    assert_eq!(PlatformRenderTargetState::READY, render_target.platform_render_target_state());

    // What the callback of wgpu does when the device is lost.
    gpu.device().mark_lost();
    assert!(context.is_lost());
    assert!(render_target.platform_render_target_state().is_corrupted);

    // Scenes that are drawn into memory do not stay on a lost device.
    let shared = VelloWgpuDevice::shared().unwrap();
    assert!(!Arc::ptr_eq(gpu.device(), &shared));
    assert!(!shared.is_lost());
}

/// The frames of [`a_frame_of_many_render_passes_is_drawn`]: what is nested
/// or repeated in each, `count` times.
#[derive(Clone, Copy, Debug)]
enum ManyPasses {
    /// Layers one after the other, each with a rectangle.
    LayersInARow,
    /// Layers inside each other, a rectangle in each.
    LayersInsideEachOther,
    /// Opacity masks one after the other: a layer and a mask layer each.
    MasksInARow,
    /// Opacity masks inside each other.
    MasksInsideEachOther,
}

fn draw_many_passes(context: &mut dyn IDrawingContextImpl, kind: ManyPasses, count: usize) {
    let brush = |index: usize| {
        ImmutableSolidColorBrush::new(Color::from_argb(200, (index * 37 % 255) as u8, 90, (index * 11 % 255) as u8))
    };
    let mask = ImmutableSolidColorBrush::new(Color::from_argb(128, 0, 0, 0));
    let bounds = Rect::new(0.0, 0.0, 256.0, 256.0);
    let rect = |index: usize| {
        RoundedRect::from_rect(Rect::new((index % 14) as f64 * 15.0, (index / 14 % 14) as f64 * 15.0, 24.0, 24.0))
    };

    context.clear(Colors::WHITE);
    match kind {
        ManyPasses::LayersInARow => {
            for index in 0..count {
                context.push_layer(bounds);
                context.draw_rectangle(Some(&brush(index)), None, rect(index), &BoxShadows::default());
                context.pop_layer();
            }
        }
        ManyPasses::LayersInsideEachOther => {
            for index in 0..count {
                context.push_layer(bounds);
                context.draw_rectangle(Some(&brush(index)), None, rect(index), &BoxShadows::default());
            }
            for _ in 0..count {
                context.pop_layer();
            }
        }
        ManyPasses::MasksInARow => {
            for index in 0..count {
                context.push_opacity_mask(&mask, bounds);
                context.draw_rectangle(Some(&brush(index)), None, rect(index), &BoxShadows::default());
                context.pop_opacity_mask();
            }
        }
        ManyPasses::MasksInsideEachOther => {
            for index in 0..count {
                context.push_opacity_mask(&mask, bounds);
                context.draw_rectangle(Some(&brush(index)), None, rect(index), &BoxShadows::default());
            }
            for _ in 0..count {
                context.pop_opacity_mask();
            }
        }
    }
}

/// What the catalog hung on (design document, section 11): a frame whose
/// scene needs more render passes than the command queue of the platform
/// holds command buffers that are not complete (64 for a queue that was
/// made without a number). `wgpu` makes a command buffer of Metal for every
/// pass and commits none of them before the last is encoded: on the queue
/// of the platform the 65th waited for one of the first 64 to complete,
/// forever, with the compositor lock held. The frames are drawn on a
/// thread of their own, and each has to be there within a time limit.
#[test]
fn a_frame_of_many_render_passes_is_drawn() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let test = "a_frame_of_many_render_passes_is_drawn";
    if MTLCreateSystemDefaultDevice().is_none() {
        println!("skipped: no adapter ({test}): the system has no Metal device");
        return;
    }
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());

    let mut hung = Vec::new();
    for mode in [VelloRenderingMode::Hybrid, VelloRenderingMode::Gpu] {
        if (mode == VelloRenderingMode::Hybrid && !cfg!(feature = "hybrid"))
            || (mode == VelloRenderingMode::Gpu && !cfg!(feature = "gpu"))
        {
            continue;
        }
        for kind in [
            ManyPasses::LayersInARow,
            ManyPasses::LayersInsideEachOther,
            ManyPasses::MasksInARow,
            ManyPasses::MasksInsideEachOther,
        ] {
            // The device of the frames, for the case that they hang: it is
            // then marked lost, so that no later test draws with it.
            let shared_device: Arc<std::sync::Mutex<Option<Arc<VelloWgpuDevice>>>> = Arc::default();
            let (sender, receiver) = mpsc::channel::<(usize, Duration, [u8; 4])>();

            let published = shared_device.clone();
            std::thread::spawn(move || {
                let Some(device) = TestMetalDevice::new(test) else { return };
                let size = PixelSize::new(256, 256);
                let window = Window::new(&device, mode, size, 1.0);
                *published.lock().unwrap_or_else(|e| e.into_inner()) = Some(window.gpu.device().clone());
                if mode == VelloRenderingMode::Gpu && !window.gpu.device().supports_compute() {
                    return;
                }

                for count in [4usize, 24, 70, 150] {
                    let started = Instant::now();
                    let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);
                    let (mut context, _) = window.render_target.create_drawing_context(&scene_info);
                    draw_many_passes(&mut *context, kind, count);
                    context.dispose();

                    let (size, pixels) = window.read_back();
                    if sender.send((count, started.elapsed(), pixel(size, &pixels, 250, 250))).is_err() {
                        return;
                    }
                }
            });

            loop {
                match receiver.recv_timeout(Duration::from_secs(20)) {
                    Ok((count, time, corner)) => {
                        let ms = time.as_secs_f64() * 1000.0;
                        println!("{test}: {mode:?}, {kind:?}, {count}: drawn in {ms:.1} ms, the corner is {corner:?}");
                        // Nothing of the frame reaches the corner: the white
                        // it was cleared to. The renderer of the GPU mode is
                        // only asked to be there in time: it has a fixed
                        // amount of memory for what is blended above the
                        // fourth layer of a pixel and draws nothing of a
                        // frame that needs more, without saying so (design
                        // document, section 11.6).
                        if mode == VelloRenderingMode::Hybrid {
                            assert_eq!([255, 255, 255, 255], corner, "{mode:?}, {kind:?}, {count}");
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        println!("{test}: {mode:?}, {kind:?}: a frame was not drawn within 20 s");
                        if let Some(device) = shared_device.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                            device.mark_lost();
                        }
                        hung.push(format!("{mode:?}, {kind:?}"));
                        break;
                    }
                }
            }
        }
    }

    assert!(hung.is_empty(), "frames that were not drawn within their time: {hung:?}");
}

/// The render target keeps the frame of the window: the compositor draws
/// what changed straight into it, inside its dirty rectangle, and the
/// drawable of the next session, which holds nothing, shows the whole
/// frame. A frame of another size starts over.
#[test]
fn the_frame_of_the_window_is_retained_and_a_dirty_rectangle_is_drawn_into_it() {
    let test = "the_frame_of_the_window_is_retained_and_a_dirty_rectangle_is_drawn_into_it";
    let Some(device) = TestMetalDevice::new(test) else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let probe = VelloMetalGpu::new(device.clone()).unwrap();

    for mode in window_modes(probe.device()) {
        let size = PixelSize::new(96, 64);
        let window = Window::new(&device, mode, size, 1.0);
        let properties = window.render_target.properties();
        assert!(properties.retains_previous_frame_contents && properties.is_suitable_for_direct_rendering);

        let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);
        let rectangle = |context: &mut dyn IDrawingContextImpl, rect: Rect, color: Color| {
            context.draw_rectangle(
                Some(&ImmutableSolidColorBrush::new(color)),
                None,
                RoundedRect::from_rect(rect),
                &BoxShadows::default(),
            );
        };

        // The first frame: nothing is retained, everything is drawn, as
        // the compositor draws it (a clip of the whole, a clear).
        let (mut context, properties) = window.render_target.create_drawing_context(&scene_info);
        assert!(!properties.previous_frame_is_retained, "{mode:?}");
        context.push_clip(Rect::new(0.0, 0.0, 96.0, 64.0));
        context.clear(Colors::TRANSPARENT);
        rectangle(&mut *context, Rect::new(0.0, 0.0, 96.0, 64.0), Color::from_rgb(250, 250, 250));
        rectangle(&mut *context, Rect::new(8.0, 8.0, 30.0, 30.0), Color::from_rgb(200, 20, 20));
        context.pop_clip();
        context.dispose();

        let (size, pixels) = window.read_back();
        assert_eq!([200, 20, 20, 255], pixel(size, &pixels, 10, 10), "{mode:?}");
        assert_eq!([250, 250, 250, 255], pixel(size, &pixels, 80, 50), "{mode:?}");

        // The second frame: a dirty rectangle is cleared and drawn again.
        // The session has the same texture here; a window has another
        // drawable, which holds nothing: the texture is cleared to show
        // that the whole frame reaches it.
        let (mut context, properties) = window.render_target.create_drawing_context(&scene_info);
        assert!(properties.previous_frame_is_retained, "{mode:?}");
        context.push_clip(Rect::new(20.0, 20.0, 40.0, 30.0));
        context.clear(Colors::TRANSPARENT);
        rectangle(&mut *context, Rect::new(0.0, 0.0, 96.0, 64.0), Color::from_rgb(250, 250, 250));
        rectangle(&mut *context, Rect::new(30.0, 30.0, 10.0, 10.0), Color::from_rgb(20, 20, 200));
        context.pop_clip();
        context.dispose();

        let (size, pixels) = window.read_back();
        // Outside the dirty rectangle: the first frame.
        assert_eq!([200, 20, 20, 255], pixel(size, &pixels, 10, 10), "{mode:?}");
        assert_eq!([250, 250, 250, 255], pixel(size, &pixels, 80, 50), "{mode:?}");
        // Inside it: the red rectangle is gone where it was not drawn
        // again, and the blue one is there.
        assert_eq!([250, 250, 250, 255], pixel(size, &pixels, 25, 25), "{mode:?}");
        assert_eq!([20, 20, 200, 255], pixel(size, &pixels, 35, 35), "{mode:?}");

        // A frame that draws nothing shows the same.
        let (mut context, properties) = window.render_target.create_drawing_context(&scene_info);
        assert!(properties.previous_frame_is_retained, "{mode:?}");
        context.dispose();
        let (_, again) = window.read_back();
        assert_eq!(pixels, again, "{mode:?}");

        // Another size: nothing is retained.
        window.platform_target.size.set(PixelSize::new(50, 40));
        let scene_info = RenderTargetSceneInfo::new(PixelSize::new(50, 40), 1.0, CompositionTransparencyLevel::None);
        let (mut context, properties) = window.render_target.create_drawing_context(&scene_info);
        assert!(!properties.previous_frame_is_retained, "{mode:?}");
        context.clear(Colors::TRANSPARENT);
        rectangle(&mut *context, Rect::new(0.0, 0.0, 20.0, 20.0), Color::from_rgb(20, 200, 20));
        context.dispose();
        let (size, pixels) = window.read_back();
        assert_eq!(PixelSize::new(50, 40), size);
        assert_eq!([20, 200, 20, 255], pixel(size, &pixels, 10, 10), "{mode:?}");
        assert_eq!([0, 0, 0, 0], pixel(size, &pixels, 30, 30), "{mode:?}");

        println!("{test}: {mode:?}: drawn");
    }
}

/// The external objects of a test: every image imported is the one texture of the test.
struct TestExternalObjects {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

struct TestExternalTexture(Retained<ProtocolObject<dyn MTLTexture>>);

impl ferroui_metal::IMetalExternalTexture for TestExternalTexture {
    fn width(&self) -> i32 {
        self.0.width() as i32
    }
    fn height(&self) -> i32 {
        self.0.height() as i32
    }
    fn samples(&self) -> i32 {
        1
    }
    fn handle(&self) -> *mut c_void {
        Retained::as_ptr(&self.0).cast_mut().cast()
    }
    fn dispose(&self) {}
}

const TEST_LUID: [u8; 8] = [7, 0, 0, 0, 0, 0, 0, 0];

impl ferroui_metal::IMetalExternalObjectsFeature for TestExternalObjects {
    fn supported_image_handle_types(&self) -> Vec<String> {
        vec!["IOSurfaceRef".into()]
    }
    fn supported_semaphore_types(&self) -> Vec<String> {
        vec![]
    }
    fn device_luid(&self) -> Option<Vec<u8>> {
        Some(TEST_LUID.to_vec())
    }
    fn get_synchronization_capabilities(
        &self,
        _: &str,
    ) -> ferroui_base::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities {
        ferroui_base::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
    }
    fn import_image(
        &self,
        _: Rc<dyn ferroui_base::platform::IPlatformHandle>,
        _: ferroui_base::platform::PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn ferroui_metal::IMetalExternalTexture> {
        Rc::new(TestExternalTexture(self.texture.clone()))
    }
    fn import_shared_event(&self, _: Rc<dyn ferroui_base::platform::IPlatformHandle>) -> Rc<dyn ferroui_metal::IMetalSharedEvent> {
        unreachable!("the tests import no shared events")
    }
    fn submit_wait(&self, _: &dyn ferroui_metal::IMetalSharedEvent, _: u64) {
        unreachable!("the tests import no shared events")
    }
    fn submit_signal(&self, _: &dyn ferroui_metal::IMetalSharedEvent, _: u64) {
        unreachable!("the tests import no shared events")
    }
}

struct TestHandle;

impl ferroui_base::platform::IPlatformHandle for TestHandle {
    fn handle(&self) -> isize {
        0
    }
    fn handle_descriptor(&self) -> Option<&str> {
        Some("IOSurfaceRef")
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The producer's storage of a frame: counts how often it is given back.
struct FrameStorage(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for FrameStorage {
    fn drop(&mut self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// An 8 by 8 texture of the device in `BGRA8Unorm`, every pixel `bgra`, as a producer's frame.
fn bgra_frame_texture(device: &TestMetalDevice, bgra: [u8; 4]) -> Retained<ProtocolObject<dyn MTLTexture>> {
    // SAFETY: a descriptor of a two-dimensional texture and the texture of the device.
    unsafe {
        let descriptor = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::BGRA8Unorm,
            8,
            8,
            false,
        );
        descriptor.setUsage(MTLTextureUsage::ShaderRead);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let texture = device.device.newTextureWithDescriptor(&descriptor).expect("a texture of the frame");
        fill_bgra_frame_texture(&texture, bgra);
        texture
    }
}

/// Writes `bgra` to every pixel of an 8 by 8 texture of [`bgra_frame_texture`].
fn fill_bgra_frame_texture(texture: &ProtocolObject<dyn MTLTexture>, bgra: [u8; 4]) {
    use objc2_metal::{MTLOrigin, MTLRegion, MTLSize};
    let pixels: Vec<u8> = std::iter::repeat_n(bgra, 64).flatten().collect();
    // SAFETY: the upload of 8 by 8 pixels of 4 bytes from a buffer of that size into a shared
    // texture of that size.
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: 8, height: 8, depth: 1 } },
            0,
            std::ptr::NonNull::new(pixels.as_ptr().cast_mut().cast()).unwrap(),
            8 * 4,
        );
    }
}

/// The value full-range Rec. 709 video `value` has on the canvas: the curve of the conversion.
fn rec709_on_canvas(value: u8) -> f64 {
    let v = (f64::from(value) / 255.0).powf(2.4);
    let srgb = if v < 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    srgb * 255.0
}

#[test]
fn a_shared_frame_is_converted_once_on_the_device_and_its_storage_given_back_after_the_gpu() {
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, PlatformGraphicsExternalImageFormat,
        PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::frames::*;
    let Some(device) = TestMetalDevice::new("a_shared_frame_is_converted_once_on_the_device") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let bgra = [200u8, 100, 50, 255];
    *device.external.borrow_mut() = Some(Rc::new(TestExternalObjects { texture: bgra_frame_texture(&device, bgra) }));
    let probe = VelloMetalGpu::new(device.clone()).unwrap();
    let modes: Vec<VelloRenderingMode> =
        window_modes(probe.device()).into_iter().filter(|mode| *mode != VelloRenderingMode::Cpu).collect();
    assert!(!modes.is_empty(), "a GPU mode");
    use ferroui_base::platform::IPlatformRenderInterfaceContext;
    let cpu = crate::vello_backend_context::VelloContext::with_gpu(probe, vec![VelloRenderingMode::Cpu]);
    assert!(cpu.public_features().is_empty(), "CPU rendering must not advertise texture import");

    for mode in modes {
        for color in [FrameColor::Srgb, FrameColor::Rec709Full] {
            let window = Window::new(&device, mode, PixelSize::new(32, 32), 1.0);
            let context = crate::vello_backend_context::VelloContext::with_gpu(window.gpu.clone(), vec![mode]);
            let feature = context
                .public_features()
                .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
                .and_then(|feature| feature.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
                .map(|feature| (*feature).clone())
                .expect("composition can discover the external objects feature of the GPU");
            let imported = feature.import_image(
                Rc::new(TestHandle),
                PlatformGraphicsExternalImageProperties {
                    width: 8,
                    height: 8,
                    format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                    memory_size: 256,
                    memory_offset: 0,
                    top_left_origin: true,
                    vulkan_properties: None,
                    dma_buf_properties: None,
                },
            );
            let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let budget = FrameBudget::new(FrameBudgetLimits::default());
            let metadata = FrameMetadata {
                identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                width: 8,
                height: 8,
                visible: FrameRegion { x: 0, y: 0, width: 8, height: 8 },
                format: FrameFormat::Bgra8,
                color,
                alpha: FrameAlpha::Opaque,
                rotation: FrameRotation::None,
                mirrored: false,
                top_left_origin: true,
                timestamp: std::time::Duration::ZERO,
                device: Some(DeviceIdentity::Luid(TEST_LUID.to_vec())),
                device_generation: feature.shared_context_generation(),
                planes: vec![FramePlane { offset: 0, stride: 32, length: 256 }],
                retained_bytes: 256,
            };

            // A frame made for an earlier device, or for another device, is refused.
            let mut stale = metadata.clone();
            stale.device_generation += 1;
            let stale = budget.lease(stale, ()).unwrap();
            assert_eq!(Some(FrameError::StaleGeneration), imported.acquire_shared_bitmap(stale).err());
            let mut other = metadata.clone();
            other.device = Some(DeviceIdentity::Luid(vec![9; 8]));
            let other = budget.lease(other, ()).unwrap();
            assert_eq!(Some(FrameError::DeviceMismatch), imported.acquire_shared_bitmap(other).err());

            let frame = budget.lease(metadata, FrameStorage(drops.clone())).unwrap();
            let counters = frame.counters();
            let bitmap = imported.acquire_shared_bitmap(frame).expect("the shared bitmap");

            // Two frames draw the bitmap: it is converted once, on the device.
            for _ in 0..2 {
                let scene_info = RenderTargetSceneInfo::new(PixelSize::new(32, 32), 1.0, CompositionTransparencyLevel::None);
                let (mut context, _) = window.render_target.create_drawing_context(&scene_info);
                context.clear(Colors::WHITE);
                context.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(0.0, 0.0, 16.0, 16.0));
                context.dispose();
            }
            let (size, pixels) = window.read_back();
            let drawn = pixel(size, &pixels, 6, 6);
            let expected: [f64; 3] = match color {
                FrameColor::Rec709Full => [rec709_on_canvas(bgra[2]), rec709_on_canvas(bgra[1]), rec709_on_canvas(bgra[0])],
                _ => [f64::from(bgra[2]), f64::from(bgra[1]), f64::from(bgra[0])],
            };
            for channel in 0..3 {
                assert!(
                    (f64::from(drawn[channel]) - expected[channel]).abs() <= 1.5,
                    "{mode:?} {color:?}: the frame on the canvas {drawn:?}, expected {expected:?}"
                );
            }
            assert_eq!(255, drawn[3], "{mode:?} {color:?}: an opaque frame");
            assert_eq!([255, 255, 255, 255], pixel(size, &pixels, 24, 24), "{mode:?} {color:?}: the canvas around it");

            let counts = counters.snapshot();
            assert_eq!(1, counts.gpu_imports, "{mode:?} {color:?}");
            assert_eq!(1, counts.gpu_conversions, "{mode:?} {color:?}: one conversion for both frames");
            assert_eq!(0, counts.preview.attempts, "{mode:?} {color:?}: nothing through memory");

            // The storage is given back once the device has read it, without waiting.
            bitmap.dispose();
            drop(bitmap);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while window.gpu.device().poll_frame_reads() {
                assert!(std::time::Instant::now() < deadline, "{mode:?} {color:?}: the device reads the frame no longer");
                std::thread::yield_now();
            }
            assert_eq!(1, drops.load(std::sync::atomic::Ordering::SeqCst), "{mode:?} {color:?}: the storage is given back once");
            assert_eq!(0, budget.usage().frames, "{mode:?} {color:?}: the budget is free again");
        }
    }
}

/// A quad over a square viewport whose diffuse material samples `bitmap`, under a white ambient
/// light and an orthographic camera: the frame in its own colours.
#[cfg(feature = "media3d")]
fn frame_on_a_quad(
    bitmap: &Arc<ferroui_base::platform::SharedBitmapImpl>,
) -> Arc<ferroui_base::rendering::scene3d::Scene3DSnapshot> {
    use ferroui_base::media::immutable::ImmutableImageBrush;
    use ferroui_base::media::imaging::Bitmap;
    use ferroui_base::media::{AlignmentX, AlignmentY, SharedBrush, Stretch, TileMode};
    use ferroui_base::{RelativePoint, RelativeRect};
    let brush = ImmutableImageBrush::new(
        Some(Rc::new(Bitmap::from_impl(bitmap.clone()))),
        AlignmentX::Center,
        AlignmentY::Center,
        Some(RelativeRect::FILL),
        1.0,
        None,
        RelativePoint::TOP_LEFT,
        Some(RelativeRect::FILL),
        Stretch::Fill,
        TileMode::None,
        None,
    );
    quad_scene(SharedBrush::from_brush(&brush))
}

/// A quad over a square viewport whose diffuse material paints with `brush`, under a white
/// ambient light and an orthographic camera.
#[cfg(feature = "media3d")]
fn quad_scene(
    brush: Option<ferroui_base::media::SharedBrush>,
) -> Arc<ferroui_base::rendering::scene3d::Scene3DSnapshot> {
    use ferroui_base::numerics::{Matrix4x4, Vector2, Vector3};
    use ferroui_base::rendering::scene3d::*;
    let positions = vec![
        Vector3::new(-1.0, -1.0, 0.0),
        Vector3::new(1.0, -1.0, 0.0),
        Vector3::new(1.0, 1.0, 0.0),
        Vector3::new(-1.0, 1.0, 0.0),
    ];
    let bounds = Scene3DBounds::of_points(positions.iter().copied());
    let mesh = Arc::new(MeshData {
        id: 7_301,
        version: 1,
        positions,
        normals: vec![Vector3::new(0.0, 0.0, 1.0); 4],
        normals_generated: false,
        texture_coordinates: vec![
            Vector2::new(0.0, 1.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(1.0, 0.0),
            Vector2::new(0.0, 0.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        bounds,
    });
    let white = Color::from_argb(255, 255, 255, 255);
    let layer = Scene3DMaterialLayer {
        kind: Scene3DMaterialKind::Diffuse,
        color: white,
        ambient_color: white,
        specular_power: 0.0,
        brush,
    };
    let (near, far) = (1.0f32, 10.0f32);
    let position = Vector3::new(0.0, 0.0, 5.0);
    let view = Matrix4x4::create_look_at(position, Vector3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 1.0, 0.0));
    let m33 = 1.0 / (near - far);
    let projection =
        Matrix4x4::new(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, m33, 0.0, 0.0, 0.0, near * m33, 1.0);
    Arc::new(Scene3DSnapshot {
        structure_generation: 1,
        record_generation: 1,
        camera_generation: 1,
        viewport: Rect::new(0.0, 0.0, 16.0, 16.0),
        camera: Some(Scene3DCamera {
            kind: Scene3DCameraKind::Orthographic,
            view,
            projection,
            position,
            near_plane_distance: near,
            far_plane_distance: far,
        }),
        models: vec![Scene3DModel {
            world: Matrix4x4::IDENTITY,
            world_bounds: bounds,
            mesh,
            front: vec![layer],
            back: Vec::new(),
        }],
        lights: vec![Scene3DLight::Ambient { color: white }],
        bounds: None,
    })
}

/// #608 D7: a material samples the converted texture of a shared frame. A frame shown flat and
/// on a quad is converted once, nothing goes through memory, and the next frame uploads no mesh.
#[cfg(feature = "media3d")]
#[test]
fn a_video_material_samples_the_frame_without_a_copy() {
    use crate::gpu::scene3d_passes::{scene3d_counters, scene_texture};
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformRenderInterfaceContext,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::frames::*;
    use ferroui_render3d::wgpu_executor::texture_counters;
    let Some(device) = TestMetalDevice::new("a_video_material_samples_the_frame_without_a_copy") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let bgra = [200u8, 100, 50, 255];
    *device.external.borrow_mut() = Some(Rc::new(TestExternalObjects { texture: bgra_frame_texture(&device, bgra) }));
    let probe = VelloMetalGpu::new(device.clone()).unwrap();
    let Some(mode) = window_modes(probe.device()).into_iter().find(|mode| *mode != VelloRenderingMode::Cpu) else {
        println!("skipped: no GPU mode in this build");
        return;
    };
    let window = Window::new(&device, mode, PixelSize::new(32, 32), 1.0);
    let context = crate::vello_backend_context::VelloContext::with_gpu(window.gpu.clone(), vec![mode]);
    let feature = context
        .public_features()
        .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        .and_then(|feature| feature.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
        .map(|feature| (*feature).clone())
        .expect("the external objects feature of the GPU");
    let imported = feature.import_image(
        Rc::new(TestHandle),
        PlatformGraphicsExternalImageProperties {
            width: 8,
            height: 8,
            format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            memory_size: 256,
            memory_offset: 0,
            top_left_origin: true,
            vulkan_properties: None,
            dma_buf_properties: None,
        },
    );
    let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let budget = FrameBudget::new(FrameBudgetLimits::default());
    let metadata = |sequence: u64| FrameMetadata {
        identity: FrameIdentity { source: 1, generation: 1, sequence },
        width: 8,
        height: 8,
        visible: FrameRegion { x: 0, y: 0, width: 8, height: 8 },
        format: FrameFormat::Bgra8,
        color: FrameColor::Srgb,
        alpha: FrameAlpha::Opaque,
        rotation: FrameRotation::None,
        mirrored: false,
        top_left_origin: true,
        timestamp: std::time::Duration::ZERO,
        device: Some(DeviceIdentity::Luid(TEST_LUID.to_vec())),
        device_generation: feature.shared_context_generation(),
        planes: vec![FramePlane { offset: 0, stride: 32, length: 256 }],
        retained_bytes: 256,
    };
    let gpu = window.gpu.device().clone();
    let draw = |scene: &Arc<ferroui_base::rendering::scene3d::Scene3DSnapshot>| {
        let drawn = scene_texture(&gpu, scene, PixelSize::new(16, 16), 1.0, false, (0, 0));
        let drawn = drawn.expect("drawn on the device");
        let texture = drawn.texture.texture();
        let (width, height) = (texture.width() as usize, texture.height() as usize);
        let mut pixels = vec![0u8; width * height * 4];
        assert!(gpu.read_texture(texture, &mut pixels));
        let index = (8 * width + 8) * 4;
        [pixels[index], pixels[index + 1], pixels[index + 2], pixels[index + 3]]
    };

    let frame = budget.lease(metadata(1), FrameStorage(drops.clone())).unwrap();
    let counters = frame.counters();
    let bitmap = imported.acquire_shared_bitmap(frame).expect("the shared bitmap");
    let uploads = texture_counters().textures_uploaded;
    let on_device = texture_counters().textures_on_device;

    let scene = frame_on_a_quad(&bitmap);
    let drawn = draw(&scene);
    for (channel, expected) in [bgra[2], bgra[1], bgra[0], 255].into_iter().enumerate() {
        assert!(drawn[channel].abs_diff(expected) <= 2, "the frame on the quad {drawn:?}");
    }
    // Shown flat as well: the same conversion.
    let scene_info = RenderTargetSceneInfo::new(PixelSize::new(32, 32), 1.0, CompositionTransparencyLevel::None);
    let (mut flat, _) = window.render_target.create_drawing_context(&scene_info);
    flat.clear(Colors::WHITE);
    flat.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 8.0, 8.0), Rect::new(0.0, 0.0, 16.0, 16.0));
    flat.dispose();
    let counts = counters.snapshot();
    assert_eq!(1, counts.gpu_imports);
    assert_eq!(1, counts.gpu_conversions, "one conversion for the quad and the flat frame");
    assert_eq!(0, counts.preview.attempts, "nothing through memory");
    assert_eq!(uploads, texture_counters().textures_uploaded, "no texels written");
    assert_eq!(on_device + 1, texture_counters().textures_on_device);

    // The next frame is drawn with the mesh and the pipelines the scene has.
    let before = scene3d_counters();
    let next = budget.lease(metadata(2), FrameStorage(drops.clone())).unwrap();
    let next = imported.acquire_shared_bitmap(next).expect("the next shared bitmap");
    let next_scene = frame_on_a_quad(&next);
    draw(&next_scene);
    let after = scene3d_counters();
    assert_eq!(before.mesh_uploads, after.mesh_uploads);
    assert_eq!(before.pipelines_created, after.pipelines_created);
    assert_eq!(uploads, texture_counters().textures_uploaded);
    assert_eq!(on_device + 2, texture_counters().textures_on_device);

    // The storage of both frames is given back once the device has read them.
    drop((scene, next_scene));
    bitmap.dispose();
    next.dispose();
    drop((bitmap, next));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while gpu.poll_frame_reads() {
        assert!(std::time::Instant::now() < deadline, "the device reads the frames no longer");
        std::thread::yield_now();
    }
    assert_eq!(2, drops.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(0, budget.usage().frames);
}

/// #608 D7: a scene whose material follows a frame slot is drawn again for a new frame with the
/// same snapshot, in the colours of that frame, and an unchanged slot draws the kept output.
#[cfg(feature = "media3d")]
#[test]
fn a_new_frame_in_the_slot_draws_the_same_snapshot_again() {
    use crate::gpu::scene3d_passes::{scene3d_counters, scene_texture};
    use ferroui_base::media::immutable::ImmutableImageBrush;
    use ferroui_base::media::{AlignmentX, AlignmentY, SharedBrush, Stretch, TileMode};
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformRenderInterfaceContext,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::frames::*;
    use ferroui_base::rendering::scene3d::Scene3DFrameSlot;
    use ferroui_base::utilities::RefCountable;
    use ferroui_base::{RelativePoint, RelativeRect};
    let Some(device) = TestMetalDevice::new("a_new_frame_in_the_slot_draws_the_same_snapshot_again") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let colors = [[200u8, 100, 50, 255], [20, 180, 240, 255]];
    let storage = bgra_frame_texture(&device, colors[0]);
    *device.external.borrow_mut() = Some(Rc::new(TestExternalObjects { texture: storage.clone() }));
    let probe = VelloMetalGpu::new(device.clone()).unwrap();
    let Some(mode) = window_modes(probe.device()).into_iter().find(|mode| *mode != VelloRenderingMode::Cpu) else {
        println!("skipped: no GPU mode in this build");
        return;
    };
    let window = Window::new(&device, mode, PixelSize::new(32, 32), 1.0);
    let context = crate::vello_backend_context::VelloContext::with_gpu(window.gpu.clone(), vec![mode]);
    let feature = context
        .public_features()
        .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        .and_then(|feature| feature.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
        .map(|feature| (*feature).clone())
        .expect("the external objects feature of the GPU");
    let budget = FrameBudget::new(FrameBudgetLimits::default());
    let acquire = |sequence: u64, bgra: [u8; 4]| {
        // The producer writes the next frame into its storage (the last one is already converted).
        fill_bgra_frame_texture(&storage, bgra);
        let imported = feature.import_image(
            Rc::new(TestHandle),
            PlatformGraphicsExternalImageProperties {
                width: 8,
                height: 8,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                memory_size: 256,
                memory_offset: 0,
                top_left_origin: true,
                vulkan_properties: None,
                dma_buf_properties: None,
            },
        );
        let metadata = FrameMetadata {
            identity: FrameIdentity { source: 2, generation: 1, sequence },
            width: 8,
            height: 8,
            visible: FrameRegion { x: 0, y: 0, width: 8, height: 8 },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: std::time::Duration::ZERO,
            device: Some(DeviceIdentity::Luid(TEST_LUID.to_vec())),
            device_generation: feature.shared_context_generation(),
            planes: vec![FramePlane { offset: 0, stride: 32, length: 256 }],
            retained_bytes: 256,
        };
        let frame = budget.lease(metadata.clone(), ()).unwrap();
        let bitmap = imported.acquire_shared_bitmap(frame).expect("the shared bitmap");
        let item = bitmap.clone();
        (RefCountable::create(bitmap, move || item.dispose()), metadata)
    };
    let tile = ImmutableImageBrush::new(
        None,
        AlignmentX::Center,
        AlignmentY::Center,
        Some(RelativeRect::FILL),
        1.0,
        None,
        RelativePoint::TOP_LEFT,
        Some(RelativeRect::FILL),
        Stretch::Fill,
        TileMode::None,
        None,
    );
    let slot = Scene3DFrameSlot::new();
    let scene = quad_scene(SharedBrush::from_frame_slot(&tile, slot.clone()));
    let gpu = window.gpu.device().clone();
    let draw = || {
        let drawn = scene_texture(&gpu, &scene, PixelSize::new(16, 16), 1.0, false, (0, 0));
        let drawn = drawn.expect("drawn on the device");
        let texture = drawn.texture.texture();
        let (width, height) = (texture.width() as usize, texture.height() as usize);
        let mut pixels = vec![0u8; width * height * 4];
        assert!(gpu.read_texture(texture, &mut pixels));
        let index = (8 * width + 8) * 4;
        [pixels[index], pixels[index + 1], pixels[index + 2], pixels[index + 3]]
    };
    let assert_frame = |drawn: [u8; 4], bgra: [u8; 4]| {
        for (channel, expected) in [bgra[2], bgra[1], bgra[0], 255].into_iter().enumerate() {
            assert!(drawn[channel].abs_diff(expected) <= 2, "{drawn:?}, expected the frame {bgra:?}");
        }
    };

    assert_eq!(0, draw()[3], "no frame yet: the material paints nothing");
    let (bitmap, metadata) = acquire(1, colors[0]);
    slot.publish(bitmap, metadata);
    assert_frame(draw(), colors[0]);

    // Nothing new: the kept output.
    let before = scene3d_counters();
    assert_frame(draw(), colors[0]);
    let after = scene3d_counters();
    assert_eq!(before.passes, after.passes, "no 3D pass for an unchanged slot");
    assert_eq!(before.cached_output_frames + 1, after.cached_output_frames);

    // A new frame in the same snapshot: one pass, no mesh or pipeline.
    let (bitmap, metadata) = acquire(2, colors[1]);
    slot.publish(bitmap, metadata);
    let before = scene3d_counters();
    assert_frame(draw(), colors[1]);
    let after = scene3d_counters();
    assert_eq!(before.passes + 1, after.passes);
    assert_eq!(before.mesh_uploads, after.mesh_uploads);
    assert_eq!(before.pipelines_created, after.pipelines_created);

    slot.clear();
    assert_eq!(0, draw()[3], "an emptied slot paints nothing");
    drop(scene);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while gpu.poll_frame_reads() {
        assert!(std::time::Instant::now() < deadline, "the device reads the frames no longer");
        std::thread::yield_now();
    }
    assert_eq!(0, budget.usage().frames, "both frames are given back");
}

#[test]
fn metal_render_target_returns_not_ready_when_surface_not_ready_or_drawable_missing() {
    struct GatedTarget {
        state: Cell<PlatformRenderTargetState>,
        begun: Cell<u32>,
    }
    struct NullSession;
    impl IMetalPlatformSurfaceRenderingSession for NullSession {
        fn texture(&self) -> *mut c_void {
            std::ptr::null_mut()
        }
        fn size(&self) -> PixelSize {
            PixelSize::new(0, 0)
        }
        fn scaling(&self) -> f64 {
            2.0
        }
        fn is_y_flipped(&self) -> bool {
            false
        }
        fn dispose(&self) {}
    }
    impl IPlatformRenderSurfaceRenderTarget for GatedTarget {
        fn state(&self) -> PlatformRenderTargetState {
            self.state.get()
        }
    }
    impl IMetalPlatformSurfaceRenderTarget for GatedTarget {
        fn begin_rendering(&self) -> Rc<dyn IMetalPlatformSurfaceRenderingSession> {
            self.begun.set(self.begun.get() + 1);
            Rc::new(NullSession)
        }
        fn dispose(&self) {}
    }

    let Some(device) = TestMetalDevice::new("metal_render_target_returns_not_ready_when_surface_not_ready_or_drawable_missing") else {
        return;
    };
    let gpu = VelloMetalGpu::new(device).unwrap();
    let gated = Rc::new(GatedTarget {
        state: Cell::new(PlatformRenderTargetState::NOT_READY_TRY_LATER),
        begun: Cell::new(0),
    });
    let target = VelloMetalRenderTarget::new(gpu, gated.clone(), vec![VelloRenderingMode::Gpu]);
    let scene_info = RenderTargetSceneInfo::new(PixelSize::new(200, 120), 2.0, CompositionTransparencyLevel::None);

    // When the platform surface reports NOT_READY_TRY_LATER (e.g. off-thread during macOS live
    // resize), `try_create_drawing_context` must return NotReady without calling `begin_rendering`.
    assert!(matches!(target.try_create_drawing_context(&scene_info), Err(RenderTargetError::NotReady(_))));
    assert_eq!(0, gated.begun.get());

    // When the surface is ready but `nextDrawable` transiently yields null, it must return
    // NotReady cleanly rather than panicking.
    gated.state.set(PlatformRenderTargetState::READY);
    assert!(matches!(target.try_create_drawing_context(&scene_info), Err(RenderTargetError::NotReady(_))));
    assert_eq!(1, gated.begun.get());
}

#[test]
fn real_io_surface_is_imported_drawn_and_retired_on_vello_metal_gpu() {
    use ferroui_base::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceContext,
        KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
        PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
    };
    use ferroui_base::rendering::composition::{
        frames::*, CompositionGpuImportedImageSynchronizationCapabilities,
    };
    use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
    use std::ffi::c_char;
    use std::sync::atomic::{AtomicUsize, Ordering};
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
    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    struct OwnedIoSurface {
        ptr: *mut c_void,
        drops: Arc<AtomicUsize>,
    }
    unsafe impl Send for OwnedIoSurface {}
    unsafe impl Sync for OwnedIoSurface {}
    impl Drop for OwnedIoSurface {
        fn drop(&mut self) {
            unsafe { CFRelease(self.ptr) };
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct RealIoSurfaceTex {
        raw: *mut c_void,
        width: i32,
        height: i32,
    }
    impl IMetalExternalTexture for RealIoSurfaceTex {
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
            self.raw
        }
        fn dispose(&self) {}
    }
    impl Drop for RealIoSurfaceTex {
        fn drop(&mut self) {
            unsafe {
                let rel_sel = sel_registerName(b"release\0".as_ptr() as *const c_char);
                let release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.raw, rel_sel);
            }
        }
    }

    struct RealIoSurfaceObjects {
        mtl_device: *mut c_void,
        luid: Vec<u8>,
    }
    impl IMetalExternalObjectsFeature for RealIoSurfaceObjects {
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
            let pf: usize = match properties.format {
                PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => 80,
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => 70,
            };
            let tex = unsafe {
                let class = objc_getClass(b"MTLTextureDescriptor\0".as_ptr() as *const c_char);
                let make_sel = sel_registerName(b"texture2DDescriptorWithPixelFormat:width:height:mipmapped:\0".as_ptr() as *const c_char);
                let make: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize, usize, bool) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let desc = make(class, make_sel, pf, properties.width as usize, properties.height as usize, false);
                let usage_sel = sel_registerName(b"setUsage:\0".as_ptr() as *const c_char);
                let set_usage: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_usage(desc, usage_sel, 0x1);
                let new_sel = sel_registerName(b"newTextureWithDescriptor:iosurface:plane:\0".as_ptr() as *const c_char);
                let new_fn: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, usize) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                new_fn(self.mtl_device, new_sel, desc, handle.handle() as *mut c_void, 0)
            };
            assert!(!tex.is_null(), "Metal failed to wrap real IOSurfaceRef");
            Rc::new(RealIoSurfaceTex { raw: tex, width: properties.width, height: properties.height })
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

    let Some(device) = TestMetalDevice::new("real_io_surface_is_imported_drawn_and_retired_on_vello_metal_gpu") else {
        return;
    };
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let luid = device.device.registryID().to_be_bytes().to_vec();
    let raw_dev = Retained::as_ptr(&device.device) as *mut c_void;
    *device.external.borrow_mut() = Some(Rc::new(RealIoSurfaceObjects { mtl_device: raw_dev, luid: luid.clone() }));

    let probe = VelloMetalGpu::new(device.clone()).unwrap();
    let mode = window_modes(probe.device())
        .into_iter()
        .find(|m| *m != VelloRenderingMode::Cpu)
        .expect("a GPU mode");
    let window = Window::new(&device, mode, PixelSize::new(32, 32), 1.0);
    let context = crate::vello_backend_context::VelloContext::with_gpu(window.gpu.clone(), vec![mode]);
    let feature = context
        .public_features()
        .remove(&TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        .and_then(|f| f.downcast::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>().ok())
        .map(|f| (*f).clone())
        .expect("Vello Metal external objects feature");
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
        assert!(!surf.is_null());
        IOSurfaceLock(surf, 0, std::ptr::null_mut());
        let base = IOSurfaceGetBaseAddress(surf) as *mut u8;
        let pitch = IOSurfaceGetBytesPerRow(surf);
        for y in 0..(h as usize) {
            for x in 0..(w as usize) {
                let off = y * pitch + x * 4;
                *base.add(off) = 200;
                *base.add(off + 1) = 100;
                *base.add(off + 2) = 50;
                *base.add(off + 3) = 255;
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
    let bitmap = imported.acquire_shared_bitmap(frame).expect("acquire Vello IOSurface bitmap");
    let scene_info = RenderTargetSceneInfo::new(PixelSize::new(32, 32), 1.0, CompositionTransparencyLevel::None);
    let (mut dc, _) = window.render_target.create_drawing_context(&scene_info);
    dc.clear(Colors::WHITE);
    dc.draw_bitmap(&*bitmap, 1.0, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(0.0, 0.0, 16.0, 16.0));
    dc.dispose();
    let elapsed_us = t0.elapsed().as_micros();
    eprintln!("vello-metal ({mode:?}) real IOSurfaceRef import+convert+draw: {elapsed_us} us");

    let (size, pixels) = window.read_back();
    let drawn = pixel(size, &pixels, 6, 6);
    assert!((i32::from(drawn[0]) - 50).abs() <= 2 && (i32::from(drawn[1]) - 100).abs() <= 2 && (i32::from(drawn[2]) - 200).abs() <= 2 && drawn[3] == 255, "got {drawn:?}");
    let counts = counters.snapshot();
    assert_eq!(1, counts.gpu_imports);
    assert_eq!(1, counts.gpu_conversions);
    assert_eq!(0, counts.preview.attempts);

    bitmap.dispose();
    drop(bitmap);
    let deadline = Instant::now() + Duration::from_secs(5);
    while window.gpu.device().poll_frame_reads() {
        assert!(Instant::now() < deadline, "Vello real IOSurface frame did not retire");
        std::thread::yield_now();
    }
    assert_eq!(1, drops.load(Ordering::SeqCst));
    assert_eq!(0, budget.usage().frames);
}
