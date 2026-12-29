//! FerroUI `AppBuilder`, `Compositor`, `TopLevel`, and language-binding integration
//! for the standalone [`ferroui_headless`] platform.

use crate::headless_session;
#[cfg(feature = "headless-harfbuzz")]
use crate::HarfBuzzApplicationExtensions;
use ferroui_base::input::raw::{RawDragEventType, RawPointerEventType};
use ferroui_base::input::{
    DragDropEffects, IDataTransfer, IKeyboardDevice, Key, KeyDeviceType, KeyboardDevice, MouseButton, MouseDevice,
    PhysicalKey, RawInputModifiers,
};
use ferroui_base::media::MediaContext;
use ferroui_base::media::imaging::WriteableBitmap;
use ferroui_base::platform::{AlphaFormat, IPlatformGraphics};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority};
use ferroui_base::{FerroLocator, LocatorExtensions, Point, Ref, Vector};
use ferroui_controls::{AppBuilder, TopLevel};
use ferroui_headless::{
    register_headless_extra_feature_provider, register_headless_force_tick_hook, register_headless_post_tick_hook,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub use ferroui_headless::{
    headless_render_interface, FerroHeadlessPlatform, FerroHeadlessPlatformOptions, HeadlessFrame,
    HeadlessPlatform, HeadlessPlatformRenderInterface, HeadlessWindowImpl, HeadlessWindowingPlatform,
    IHeadlessTouchPointer, SharedHeadlessOptions,
};
#[cfg(all(target_os = "macos", feature = "headless-metal"))]
pub use ferroui_headless::{MetalFramePresentation, OffscreenMetalGraphics, OffscreenMetalSurface};
pub use headless_session::{
    FerroTestApplicationAttribute, FerroTestAssembly, FerroTestIsolationAttribute, FerroTestIsolationLevel,
    HeadlessUnitTestSession, HeadlessUnitTestTask,
};

static NEXT_TOUCH_POINT_ID: AtomicI64 = AtomicI64::new(0);

ferroui_base::ferro_thread_local! {
    static COMPOSITOR: RefCell<Option<Rc<Compositor>>> = const { RefCell::new(None) };
    static HOOKS_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Returns the headless [`Compositor`] active on the calling thread, if initialized.
pub fn headless_compositor() -> Option<Rc<Compositor>> {
    COMPOSITOR.with(|slot| slot.borrow().clone())
}

/// Drops the headless [`Compositor`] and releases any offscreen Vulkan graphics on the calling thread.
pub fn release_headless_compositor() {
    let old = COMPOSITOR.with(|slot| slot.borrow_mut().take());
    drop(old);
    FerroHeadlessPlatform::release_vulkan_graphics();
}

fn ensure_headless_hooks_registered() {
    HOOKS_REGISTERED.with(|registered| {
        if registered.replace(true) {
            return;
        }
        register_headless_extra_feature_provider(Rc::new(|_window, feature_type| {
            if feature_type == TypeId::of::<Compositor>() {
                return headless_compositor().map(|c| Rc::new(c) as Rc<dyn Any>);
            }
            None
        }));
        register_headless_force_tick_hook(Some(Rc::new(|_count| {
            let Some(compositor) = headless_compositor() else {
                panic!("Compositor is not initialized.");
            };

            let frame = DispatcherFrame::new();
            // Wait for the rendered signal so a capture right after holds the committed frame.
            let batch = compositor.request_commit_async();
            let continuation_frame = frame.clone();
            batch.rendered().on_completed(move || continuation_frame.set_continue(false));
            Dispatcher::current_dispatcher().push_frame(&frame);
        })));
        register_headless_post_tick_hook(Some(Rc::new(|| {
            // The animations go on with a frame that is played, also where nothing was to be drawn in the one before
            // (not from upstream, DEVIATIONS.md).
            if let Some(context) = FerroLocator::current().get_service::<MediaContext>() {
                context.frame_was_played();
            }
        })));
    });
}

fn finish_headless_integration(
    options: &SharedHeadlessOptions,
    graphics: Option<Arc<dyn IPlatformGraphics>>,
) {
    #[cfg(feature = "headless-language-binding")]
    register_conversion();

    ensure_headless_hooks_registered();

    let use_shared_mouse_device = options.read().use_shared_mouse_device;
    let locator = FerroLocator::current_mutable();
    if use_shared_mouse_device == Some(true) {
        MouseDevice::reset_primary_for_unit_tests();
        locator.bind_to_self(MouseDevice::primary());
    }

    let keyboard_device: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
    locator.bind::<dyn IKeyboardDevice>().to_constant(keyboard_device);

    ferroui_base::ensure_platform_core_hooks();
    let compositor = Compositor::new(graphics, false);
    COMPOSITOR.with(|slot| *slot.borrow_mut() = Some(compositor));
}

/// Initializes the standalone headless platform and wires FerroUI's `Compositor`,
/// `KeyboardDevice`, optional shared `MouseDevice`, and language-binding conversions.
pub fn initialize_headless_platform(options: &SharedHeadlessOptions) {
    release_headless_compositor();
    let _ = FerroHeadlessPlatform::initialize_standalone(options);
    finish_headless_integration(options, None);
}

/// Initializes the headless platform with optional offscreen Metal graphics on macOS (#2529).
#[cfg(all(target_os = "macos", feature = "headless-metal"))]
pub fn initialize_headless_metal(
    options: &SharedHeadlessOptions,
    presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
) {
    release_headless_compositor();
    let (_, graphics) = FerroHeadlessPlatform::initialize_standalone_metal(options, presentation);
    finish_headless_integration(options, graphics);
}

/// Initializes the headless platform with optional offscreen Vulkan graphics (#2412).
#[cfg(feature = "headless-vulkan")]
pub fn initialize_headless_vulkan(
    options: &SharedHeadlessOptions,
    vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
) {
    release_headless_compositor();
    let (_, graphics) = FerroHeadlessPlatform::initialize_standalone_vulkan(options, vulkan_options);
    finish_headless_integration(options, graphics);
}

/// The `use_headless` extension of [`AppBuilder`].
pub trait FerroHeadlessPlatformExtensions {
    /// Uses the headless platform: its windowing subsystem, the standard runtime
    /// platform, the HarfBuzz text shaper (when `headless-harfbuzz` is enabled),
    /// and with [`use_headless_drawing`](FerroHeadlessPlatformOptions::use_headless_drawing),
    /// its rendering subsystem.
    fn use_headless(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;
}

impl FerroHeadlessPlatformExtensions for AppBuilder {
    fn use_headless(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        SharedHeadlessOptions::new(opts).used_by(self)
    }
}

/// Extension on [`SharedHeadlessOptions`] to register the headless platform with an [`AppBuilder`].
pub trait SharedHeadlessOptionsExt {
    /// Uses the headless platform with these shared options.
    fn used_by(self, builder: &AppBuilder) -> AppBuilder;
}

impl SharedHeadlessOptionsExt for SharedHeadlessOptions {
    fn used_by(self, builder: &AppBuilder) -> AppBuilder {
        if self.read().use_headless_drawing {
            drop(builder.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let builder = builder
            .use_standard_runtime_platform_subsystem()
            .use_windowing_subsystem(move || initialize_headless_platform(&self), "Headless");
        #[cfg(feature = "headless-harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

/// Optional offscreen Metal GPU extension for [`AppBuilder`] on macOS (feature `headless-metal`, #2529).
#[cfg(all(target_os = "macos", feature = "headless-metal"))]
pub trait FerroHeadlessMetalExtensions {
    /// Uses the headless platform with Metal offscreen rendering and `Kept` frame readback.
    fn use_headless_metal(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;

    /// Uses the headless platform with Metal offscreen rendering and an explicit presentation mode.
    fn use_headless_metal_with_presentation(
        &self,
        opts: FerroHeadlessPlatformOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) -> AppBuilder;
}

#[cfg(all(target_os = "macos", feature = "headless-metal"))]
impl FerroHeadlessMetalExtensions for AppBuilder {
    fn use_headless_metal(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        self.use_headless_metal_with_presentation(
            opts,
            ferroui_metal::offscreen::OffscreenFramePresentation::Kept,
        )
    }

    fn use_headless_metal_with_presentation(
        &self,
        opts: FerroHeadlessPlatformOptions,
        presentation: ferroui_metal::offscreen::OffscreenFramePresentation,
    ) -> AppBuilder {
        if opts.use_headless_drawing {
            drop(self.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let options = SharedHeadlessOptions::new(opts);
        let builder = self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            move || initialize_headless_metal(&options, presentation),
            "HeadlessMetal",
        );
        #[cfg(feature = "headless-harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

/// Optional offscreen Vulkan GPU extension for [`AppBuilder`] (#2412).
#[cfg(feature = "headless-vulkan")]
pub trait FerroHeadlessVulkanExtensions {
    /// Uses the headless platform with default [`OffscreenVulkanOptions`](ferroui_vulkan::offscreen::OffscreenVulkanOptions).
    fn use_headless_vulkan(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder;

    /// Uses the headless platform with explicit [`OffscreenVulkanOptions`](ferroui_vulkan::offscreen::OffscreenVulkanOptions).
    fn use_headless_vulkan_with_options(
        &self,
        opts: FerroHeadlessPlatformOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) -> AppBuilder;
}

#[cfg(feature = "headless-vulkan")]
impl FerroHeadlessVulkanExtensions for AppBuilder {
    fn use_headless_vulkan(&self, opts: FerroHeadlessPlatformOptions) -> AppBuilder {
        self.use_headless_vulkan_with_options(opts, ferroui_vulkan::offscreen::OffscreenVulkanOptions::default())
    }

    fn use_headless_vulkan_with_options(
        &self,
        opts: FerroHeadlessPlatformOptions,
        vulkan_options: ferroui_vulkan::offscreen::OffscreenVulkanOptions,
    ) -> AppBuilder {
        if opts.use_headless_drawing {
            drop(self.use_rendering_subsystem(HeadlessPlatformRenderInterface::initialize, "Headless"));
        }
        let options = SharedHeadlessOptions::new(opts);
        let builder = self.use_standard_runtime_platform_subsystem().use_windowing_subsystem(
            move || initialize_headless_vulkan(&options, vulkan_options.clone()),
            "HeadlessVulkan",
        );
        #[cfg(feature = "headless-harfbuzz")]
        let builder = builder.use_harfbuzz();
        builder
    }
}

// --- HeadlessWindowExtensions on TopLevel --------------------------------------------------------

/// Set of extension methods to simplify usage of FerroUI.Headless platform on [`TopLevel`].
pub trait HeadlessWindowExtensions {
    /// Triggers a renderer timer tick and captures last rendered frame.
    fn capture_rendered_frame(&self) -> Option<WriteableBitmap>;

    /// Reads last rendered frame.
    ///
    /// Note, in order to trigger rendering timer,
    /// [`FerroHeadlessPlatform::force_render_timer_tick`] method should be
    /// called.
    ///
    /// # Panics
    /// Panics if the application uses headless drawing (`use_headless_drawing == true`).
    fn get_last_rendered_frame(&self) -> Option<WriteableBitmap>;

    /// Simulates a keyboard press on the headless window/toplevel.
    fn key_press(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>);

    /// Simulates a keyboard press on the headless window/toplevel, as if typed on QWERTY.
    fn key_press_qwerty(&self, physical_key: PhysicalKey, modifiers: RawInputModifiers);

    /// Simulates a keyboard release on the headless window/toplevel.
    fn key_release(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>);

    /// Simulates a keyboard release on the headless window/toplevel, as if typed on QWERTY.
    fn key_release_qwerty(&self, physical_key: PhysicalKey, modifiers: RawInputModifiers);

    /// Simulates a text input event on the headless window/toplevel.
    fn key_text_input(&self, text: &str);

    /// Simulates a mouse down on the headless window/toplevel.
    fn mouse_down(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers);

    /// Simulates a mouse move on the headless window/toplevel.
    fn mouse_move(&self, point: Point, modifiers: RawInputModifiers);

    /// Simulates a mouse up on the headless window/toplevel.
    fn mouse_up(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers);

    /// Simulates a mouse wheel on the headless window/toplevel.
    fn mouse_wheel(&self, point: Point, delta: Vector, modifiers: RawInputModifiers);

    /// Begins a simulated touch contact on the headless window/toplevel.
    fn touch_begin(&self, point: Point, modifiers: RawInputModifiers) -> Rc<dyn IHeadlessTouchPointer>;

    /// Moves a simulated touch contact started by [`touch_begin`](Self::touch_begin).
    fn touch_move(&self, touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers);

    /// Ends a simulated touch contact started by [`touch_begin`](Self::touch_begin).
    fn touch_end(&self, touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers);

    /// Simulates a drag and drop target event on the headless window/toplevel.
    fn drag_drop(
        &self,
        point: Point,
        type_: RawDragEventType,
        data: Rc<dyn IDataTransfer>,
        effects: DragDropEffects,
        modifiers: RawInputModifiers,
    );

    /// Changes the render scaling (DPI scaling) of the headless window/toplevel.
    fn set_render_scaling(&self, scaling: f64);
}

#[cfg(feature = "headless-language-binding")]
struct SharedTopLevel(Ref<TopLevel>);

#[cfg(feature = "headless-language-binding")]
macro_rules! forward_headless_ext {
    ($($name:ident($($argument:ident: $kind:ty),*) $(-> $result:ty)?;)*) => {$(
        fn $name(&self, $($argument: $kind),*) $(-> $result)? {
            TopLevel::$name(&self.0, $($argument),*)
        }
    )*};
}

#[cfg(feature = "headless-language-binding")]
impl HeadlessWindowExtensions for SharedTopLevel {
    forward_headless_ext! {
        capture_rendered_frame() -> Option<WriteableBitmap>;
        get_last_rendered_frame() -> Option<WriteableBitmap>;
        key_press(key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>);
        key_press_qwerty(physical_key: PhysicalKey, modifiers: RawInputModifiers);
        key_release(key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>);
        key_release_qwerty(physical_key: PhysicalKey, modifiers: RawInputModifiers);
        key_text_input(text: &str);
        mouse_down(point: Point, button: MouseButton, modifiers: RawInputModifiers);
        mouse_move(point: Point, modifiers: RawInputModifiers);
        mouse_up(point: Point, button: MouseButton, modifiers: RawInputModifiers);
        mouse_wheel(point: Point, delta: Vector, modifiers: RawInputModifiers);
        touch_begin(point: Point, modifiers: RawInputModifiers) -> Rc<dyn IHeadlessTouchPointer>;
        touch_move(touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers);
        touch_end(touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers);
        drag_drop(point: Point, type_: RawDragEventType, data: Rc<dyn IDataTransfer>, effects: DragDropEffects, modifiers: RawInputModifiers);
        set_render_scaling(scaling: f64);
    }
}

#[cfg(feature = "headless-language-binding")]
impl PartialEq for dyn HeadlessWindowExtensions {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

#[cfg(feature = "headless-language-binding")]
fn register_conversion() {
    use ferroui_base::data::core::ValueTypes;
    ValueTypes::register_interface::<TopLevel, Rc<dyn HeadlessWindowExtensions>>(|top_level| {
        Rc::new(SharedTopLevel(top_level)) as Rc<dyn HeadlessWindowExtensions>
    });
}

fn frame_to_writeable_bitmap(frame: HeadlessFrame) -> WriteableBitmap {
    WriteableBitmap::from_pixels(
        frame.format(),
        AlphaFormat::Opaque,
        frame.pixels(),
        frame.size(),
        frame.dpi(),
        frame.row_bytes(),
    )
}

impl HeadlessWindowExtensions for TopLevel {
    fn capture_rendered_frame(&self) -> Option<WriteableBitmap> {
        let mut bitmap = None;
        run_jobs_on_impl(self, |w| bitmap = w.last_frame().map(frame_to_writeable_bitmap));
        bitmap
    }

    fn get_last_rendered_frame(&self) -> Option<WriteableBitmap> {
        if HeadlessPlatformRenderInterface::is_current() {
            panic!(
                "To capture a rendered frame, make sure that headless application was initialized with the Skia backend and disabled 'use_headless_drawing' in the 'FerroHeadlessPlatformOptions'."
            );
        }

        with_impl(self, |w| w.last_frame().map(frame_to_writeable_bitmap))
    }

    fn key_press(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>) {
        run_jobs_on_impl(self, |w| w.key_press(key, modifiers, physical_key, key_symbol));
    }

    fn key_press_qwerty(&self, physical_key: PhysicalKey, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| {
            w.key_press(physical_key.to_qwerty_key(), modifiers, physical_key, physical_key.to_qwerty_key_symbol(false))
        });
    }

    fn key_release(&self, key: Key, modifiers: RawInputModifiers, physical_key: PhysicalKey, key_symbol: Option<&str>) {
        run_jobs_on_impl(self, |w| w.key_release(key, modifiers, physical_key, key_symbol));
    }

    fn key_release_qwerty(&self, physical_key: PhysicalKey, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| {
            w.key_release(physical_key.to_qwerty_key(), modifiers, physical_key, physical_key.to_qwerty_key_symbol(false))
        });
    }

    fn key_text_input(&self, text: &str) {
        run_jobs_on_impl(self, |w| w.text_input(text));
    }

    fn mouse_down(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| w.mouse_down(point, button, modifiers));
    }

    fn mouse_move(&self, point: Point, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| w.mouse_move(point, modifiers));
    }

    fn mouse_up(&self, point: Point, button: MouseButton, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| w.mouse_up(point, button, modifiers));
    }

    fn mouse_wheel(&self, point: Point, delta: Vector, modifiers: RawInputModifiers) {
        run_jobs_on_impl(self, |w| w.mouse_wheel(point, delta, modifiers));
    }

    fn touch_begin(&self, point: Point, modifiers: RawInputModifiers) -> Rc<dyn IHeadlessTouchPointer> {
        let touch_point_id = NEXT_TOUCH_POINT_ID.fetch_add(1, Ordering::SeqCst) + 1;
        run_jobs_on_impl(self, |w| w.touch(point, touch_point_id, RawPointerEventType::TouchBegin, modifiers));
        Rc::new(HeadlessTouchPointer {
            top_level: self.to_ref(),
            touch_point_id,
            position: Cell::new(point),
            pressed: Cell::new(true),
        })
    }

    fn touch_move(&self, touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers) {
        get_touch_pointer(self, touch_pointer).move_(point, modifiers);
    }

    fn touch_end(&self, touch_pointer: &dyn IHeadlessTouchPointer, point: Point, modifiers: RawInputModifiers) {
        get_touch_pointer(self, touch_pointer).end(point, modifiers);
    }

    fn drag_drop(
        &self,
        point: Point,
        type_: RawDragEventType,
        data: Rc<dyn IDataTransfer>,
        effects: DragDropEffects,
        modifiers: RawInputModifiers,
    ) {
        run_jobs_on_impl(self, |w| w.drag_drop(point, type_, data, effects, modifiers));
    }

    fn set_render_scaling(&self, scaling: f64) {
        run_jobs_on_impl(self, |w| w.set_render_scaling(scaling));
    }
}

/// Whether `top_level` is a window of the headless platform that is not disposed.
pub fn is_headless_window(top_level: &TopLevel) -> bool {
    has_headless_impl(top_level)
}

/// The last frame `top_level` rendered, shared without a copy.
pub fn last_frame(top_level: &TopLevel) -> Option<HeadlessFrame> {
    if !has_headless_impl(top_level) || HeadlessPlatformRenderInterface::is_current() {
        return None;
    }
    with_impl(top_level, |w| w.last_frame())
}

/// Number of frames rendered by `top_level`'s active surface (works even when GPU readback is disabled).
pub fn last_frame_number(top_level: &TopLevel) -> u64 {
    if !has_headless_impl(top_level) || HeadlessPlatformRenderInterface::is_current() {
        return 0;
    }
    with_impl(top_level, |w| w.frame_number())
}

/// Simulates a key of `device` going down (`down`) or up on the headless window/toplevel (not
/// from upstream, #2042): the buttons of a gamepad and of a remote arrive as keys of their device,
/// which directional (XY) focus navigation tells from the keyboard. Runs the jobs and renders
/// before and after, as the extensions do.
pub fn key_event(
    top_level: &TopLevel,
    down: bool,
    key: Key,
    modifiers: RawInputModifiers,
    physical_key: PhysicalKey,
    key_symbol: Option<&str>,
    device: KeyDeviceType,
) {
    run_jobs_on_impl(top_level, |w| w.key_event(down, key, modifiers, physical_key, key_symbol, device));
}

fn run_jobs_on_impl(top_level: &TopLevel, action: impl FnOnce(&HeadlessWindowImpl)) {
    run_jobs_and_render();
    with_impl(top_level, action);
    run_jobs_and_render();
}

fn run_jobs_and_render() {
    let dispatcher = Dispatcher::ui_thread();
    for _ in 0..10 {
        dispatcher.run_jobs(None);
        FerroHeadlessPlatform::force_render_timer_tick(1);
        if !dispatcher.has_jobs_with_priority(DispatcherPriority::SYSTEM_IDLE) {
            return;
        }
    }
    dispatcher.run_jobs(None);
}

fn with_impl<R>(top_level: &TopLevel, f: impl FnOnce(&HeadlessWindowImpl) -> R) -> R {
    let Some(platform_impl) = top_level.platform_impl() else {
        panic!("Cannot access a disposed object.\nObject name: '{}'.", top_level.get_type().name());
    };
    match platform_impl.as_any().downcast_ref::<HeadlessWindowImpl>() {
        Some(headless) => f(headless),
        None => panic!("TopLevel must be a headless window."),
    }
}

fn has_headless_impl(top_level: &TopLevel) -> bool {
    top_level
        .platform_impl()
        .is_some_and(|platform_impl| platform_impl.as_any().downcast_ref::<HeadlessWindowImpl>().is_some())
}

fn get_touch_pointer<'a>(top_level: &TopLevel, touch_pointer: &'a dyn IHeadlessTouchPointer) -> &'a HeadlessTouchPointer {
    let Some(headless_touch_pointer) = touch_pointer.as_any().downcast_ref::<HeadlessTouchPointer>() else {
        panic!("The touch pointer was not created by TouchBegin. (Parameter 'touchPointer')");
    };
    if headless_touch_pointer.top_level != top_level.to_ref() {
        panic!("The touch pointer belongs to a different toplevel. (Parameter 'touchPointer')");
    }
    headless_touch_pointer
}

struct HeadlessTouchPointer {
    top_level: Ref<TopLevel>,
    touch_point_id: i64,
    position: Cell<Point>,
    pressed: Cell<bool>,
}

impl HeadlessTouchPointer {
    fn move_(&self, point: Point, modifiers: RawInputModifiers) {
        self.throw_if_released();
        let touch_point_id = self.touch_point_id;
        run_jobs_on_impl(&self.top_level, |w| w.touch(point, touch_point_id, RawPointerEventType::TouchUpdate, modifiers));
        self.position.set(point);
    }

    fn end(&self, point: Point, modifiers: RawInputModifiers) {
        self.throw_if_released();
        self.pressed.set(false);
        let touch_point_id = self.touch_point_id;
        run_jobs_on_impl(&self.top_level, |w| w.touch(point, touch_point_id, RawPointerEventType::TouchEnd, modifiers));
    }

    fn throw_if_released(&self) {
        if !self.pressed.get() {
            panic!("The touch pointer has already been released.");
        }
    }
}

impl IDisposable for HeadlessTouchPointer {
    fn dispose(&self) {
        if !self.pressed.get() {
            return;
        }
        self.pressed.set(false);
        if has_headless_impl(&self.top_level) {
            let position = self.position.get();
            let touch_point_id = self.touch_point_id;
            run_jobs_on_impl(&self.top_level, |w| {
                w.touch(position, touch_point_id, RawPointerEventType::TouchCancel, RawInputModifiers::empty())
            });
        }
    }
}

impl IHeadlessTouchPointer for HeadlessTouchPointer {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// --- Language-binding stand-ins ------------------------------------------------------------------

/// Returns a headless stand-in service for language bindings (`ferroui_base::language_binding::set_stand_ins`).
#[cfg(feature = "headless")]
pub fn stand_in(service: TypeId) -> Option<ferroui_base::ServiceHandle> {
    use ferroui_base::animation::IGlobalClock;
    use ferroui_base::input::platform::PlatformHotkeyConfiguration;
    use ferroui_base::media::MediaContext;
    use ferroui_base::platform::{
        IAssetLoader, ICursorFactory, IFontManagerImpl, IPlatformRenderInterface, StandardAssetLoader,
    };
    use ferroui_controls::platform::IPlatformIconLoader;
    use ferroui_headless::{HeadlessCursorFactoryStub, HeadlessFontManagerStub, HeadlessIconLoaderStub};

    fn handle<T: ?Sized + 'static>(service: Rc<T>) -> Option<ferroui_base::ServiceHandle> {
        Some(Rc::new(service))
    }

    let is = |other: TypeId| service == other;
    if is(TypeId::of::<dyn IPlatformRenderInterface>()) {
        handle::<dyn IPlatformRenderInterface>(HeadlessPlatformRenderInterface::new())
    } else if is(TypeId::of::<dyn IFontManagerImpl>()) {
        handle::<dyn IFontManagerImpl>(Rc::new(HeadlessFontManagerStub::new()))
    } else if is(TypeId::of::<dyn ICursorFactory>()) {
        handle::<dyn ICursorFactory>(Rc::new(HeadlessCursorFactoryStub))
    } else if is(TypeId::of::<dyn IPlatformIconLoader>()) {
        handle::<dyn IPlatformIconLoader>(Rc::new(HeadlessIconLoaderStub))
    } else if is(TypeId::of::<dyn IKeyboardDevice>()) {
        handle::<dyn IKeyboardDevice>(KeyboardDevice::new())
    } else if is(TypeId::of::<dyn IAssetLoader>()) {
        handle::<dyn IAssetLoader>(Rc::new(StandardAssetLoader::new(None)))
    } else if is(TypeId::of::<dyn IGlobalClock>()) {
        handle::<dyn IGlobalClock>(MediaContext::instance().clock())
    } else if is(TypeId::of::<PlatformHotkeyConfiguration>()) {
        handle(Rc::new(PlatformHotkeyConfiguration::default()))
    } else {
        #[cfg(feature = "harfbuzz")]
        if is(TypeId::of::<dyn ferroui_base::platform::ITextShaperImpl>()) {
            return handle::<dyn ferroui_base::platform::ITextShaperImpl>(Rc::new(
                ferroui_harfbuzz::HarfBuzzTextShaper::new(),
            ));
        }
        None
    }
}
