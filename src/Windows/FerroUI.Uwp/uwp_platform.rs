//! The platform of the host and the lifetime of its one view, after the
//! platform of the Linux framebuffer (`ferroui-linuxframebuffer`,
//! `linux_framebuffer_platform.rs`), which hosts one top-level on a surface
//! it owns in the same way (docs/porting/uwp-xbox.md, section 3.1).
//!
//! `Win32Platform::initialize` is not called: it sets up windows, the
//! message window, the clipboard, OLE, the awareness of DPI and the
//! registry, none of which a UWP application has. The platform registers
//! what a top-level over a host's surface needs: the dispatcher of the
//! `CoreDispatcher`, a render loop on the UI thread, a cursor factory
//! without cursors, a keyboard device, the default settings, the hotkeys,
//! the platform graphics of ANGLE (when using `AngleCoreWindow`), and the
//! compositor.

/// Default render loop rate when the HDMI display mode cannot be queried.
pub const DEFAULT_RENDER_FPS: i32 = 60;
/// Lower bound for display-matched render loop tick rates.
pub const MIN_RENDER_FPS: i32 = 30;
/// Upper bound for display-matched render loop tick rates (e.g. 120 Hz / 240 Hz displays).
pub const MAX_RENDER_FPS: i32 = 240;

/// Snapshot of the active HDMI display mode reported by `HdmiDisplayInformation`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdmiModeSummary {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f64,
    pub bits_per_pixel: u16,
    pub hdr10_supported: bool,
    pub render_fps: i32,
}

/// Converts a display refresh rate in Hz (for example `59.94`, `60.0`, `119.88`, `120.0`) into a
/// clamped integer render-loop tick rate (`30..=240`), falling back to `60` when absent or invalid.
pub fn render_fps_from_refresh_hz(refresh_hz: Option<f64>) -> i32 {
    match refresh_hz {
        Some(hz) if hz.is_finite() && hz > 0.0 => {
            (hz.round() as i32).clamp(MIN_RENDER_FPS, MAX_RENDER_FPS)
        }
        _ => DEFAULT_RENDER_FPS,
    }
}

#[cfg(any(windows, test))]
mod services {
    use ferroui_base::input::platform::{KeyGestureFormatInfo, PlatformHotkeyConfiguration};
    use ferroui_base::input::{IKeyboardDevice, KeyModifiers, KeyboardDevice, StandardCursorType};
    use ferroui_base::platform::{
        DefaultPlatformSettings, ICursorFactory, ICursorImpl, IPlatformGraphics, IPlatformSettings,
        SharedBitmapImpl,
    };
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::rendering::{IRenderLoop, IRenderTimer, RenderLoop, UiThreadRenderTimer};
    use ferroui_base::{FerroLocator, PixelPoint};
    use ferroui_controls::platform::{IPlatformIconLoader, IWindowIconImpl};
    use ferroui_rendering_contracts::media::imaging::Bitmap;
    use std::any::Any;
    use std::collections::HashMap;
    use std::io;
    use std::rc::Rc;
    use std::sync::Arc;

    struct CursorStub;

    impl ICursorImpl for CursorStub {
        fn dispose(&self) {}

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// The cursor factory of a window without a pointer: an Xbox shows no
    /// cursor unless the application asks for the mouse mode.
    #[derive(Default)]
    struct CursorFactoryStub;

    impl ICursorFactory for CursorFactoryStub {
        fn get_cursor(&self, _cursor_type: StandardCursorType) -> Rc<dyn ICursorImpl> {
            Rc::new(CursorStub)
        }

        fn create_cursor(&self, _cursor: &Bitmap, _hot_spot: PixelPoint) -> Rc<dyn ICursorImpl> {
            Rc::new(CursorStub)
        }
    }

    struct IconStub;

    impl IWindowIconImpl for IconStub {
        fn save(&self, _output_stream: &mut dyn io::Write) -> io::Result<()> {
            Ok(())
        }
    }

    /// The icon loader of a platform without window icons.
    #[derive(Default)]
    struct IconLoaderStub;

    impl IPlatformIconLoader for IconLoaderStub {
        fn load_icon_from_file(&self, _file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
            Ok(Rc::new(IconStub))
        }

        fn load_icon_from_stream(
            &self,
            _stream: &mut dyn io::Read,
        ) -> io::Result<Rc<dyn IWindowIconImpl>> {
            Ok(Rc::new(IconStub))
        }

        fn load_icon_from_bitmap(&self, _bitmap: Arc<SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
            Rc::new(IconStub)
        }
    }

    /// Registers the UWP host's platform services and compositor on the current UI thread's
    /// `FerroLocator`.
    pub(super) fn register_platform_services(
        render_fps: i32,
        graphics: Option<Arc<dyn IPlatformGraphics>>,
    ) {
        // The UI thread renders: the swap chain of the window is created,
        // resized and presented on the thread that owns the window.
        let timer: Arc<dyn IRenderTimer> = Arc::new(UiThreadRenderTimer::new(render_fps));
        let render_loop: Arc<dyn IRenderLoop> = RenderLoop::from_timer(timer);
        let keyboard_device: Rc<dyn IKeyboardDevice> = KeyboardDevice::new();
        let platform_settings: Rc<dyn IPlatformSettings> = Rc::new(DefaultPlatformSettings::new());
        let locator = FerroLocator::current_mutable();
        if let Some(graphics) = graphics.clone() {
            locator
                .bind::<Arc<dyn IPlatformGraphics>>()
                .to_constant(Rc::new(graphics));
        }
        locator
            .bind::<Arc<dyn IRenderLoop>>()
            .to_constant(Rc::new(render_loop))
            .bind::<dyn ICursorFactory>()
            .to_transient::<CursorFactoryStub>(|stub| stub)
            .bind::<dyn IKeyboardDevice>()
            .to_constant(keyboard_device)
            .bind::<dyn IPlatformIconLoader>()
            .to_singleton::<IconLoaderStub>(|stub| stub)
            .bind::<dyn IPlatformSettings>()
            .to_constant(platform_settings)
            .bind_to_self(Rc::new(PlatformHotkeyConfiguration::new(
                KeyModifiers::CONTROL,
            )))
            .bind_to_self(Rc::new(KeyGestureFormatInfo::new(
                Some(HashMap::new()),
                "Win",
                "Ctrl",
                "Alt",
                "Shift",
            )));
        ferroui_base::ensure_platform_core_hooks();
        locator.bind_to_self(Compositor::new(graphics, false));
    }
}

#[cfg(windows)]
pub(crate) use imp::initialize_platform;
#[cfg(windows)]
pub use imp::{current_hdmi_mode_summary, UwpLifetime};

#[cfg(windows)]
mod imp {
    use super::services::register_platform_services;
    use super::{render_fps_from_refresh_hz, HdmiModeSummary};
    use crate::framework_view::UwpSurfaceKind;
    use crate::interop::ICoreDispatcher;
    use crate::uwp_dispatcher_impl::UwpDispatcherImpl;
    use crate::uwp_gamepad::{self, GamepadSource};
    use crate::uwp_input::KeyInput;
    use crate::{uwp_log, GamepadMotors, GamepadState};
    use ferroui_base::input::{IInputRoot, InputElement};
    use ferroui_base::platform::IPlatformGraphics;
    use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
    use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
    use ferroui_base::utilities::HandlerList;
    use ferroui_base::{Ref, Size};
    use ferroui_controls::application_lifetimes::{
        ControlledApplicationLifetimeExitEventArgs, ControlledApplicationLifetimeStartupEventArgs,
        IApplicationLifetime, IControlledApplicationLifetime, ISingleTopLevelApplicationLifetime,
        ISingleViewApplicationLifetime,
    };
    use ferroui_controls::embedding::EmbeddableControlRoot;
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_controls::primitives::AdornerLayer;
    use ferroui_controls::{Control, TopLevel};
    use ferroui_microcom::{ComPtr, HResult};
    use ferroui_win32::open_gl::angle::{AnglePlatformGraphics, AngleWin32PlatformGraphicsFactory};
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::any::Any;
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};
    use std::sync::Arc;

    /// Queries the active HDMI display mode for the current `CoreWindow` view when available
    /// (Xbox Series X/S HDMI output; returns `None` on desktop Windows or non-HDMI displays).
    pub fn current_hdmi_mode_summary() -> Option<HdmiModeSummary> {
        let info = crate::hdmi::Display::current_view()
            .ok()?
            .current_mode()
            .ok()?
            .info()
            .ok()?;
        let render_fps = render_fps_from_refresh_hz(Some(info.refresh_hz));
        Some(HdmiModeSummary {
            width: info.width,
            height: info.height,
            refresh_hz: info.refresh_hz,
            bits_per_pixel: info.bits_per_pixel,
            hdr10_supported: info.hdr10_supported,
            render_fps,
        })
    }

    /// Registers the platform's services with the service locator of the UI
    /// thread (the thread of the view), whose dispatcher becomes the
    /// `CoreDispatcher` of the window.
    ///
    /// ANGLE Direct3D 11 platform graphics are initialized strictly when
    /// `surface_kind == UwpSurfaceKind::AngleCoreWindow`; native Direct3D 12
    /// (`CompositionSwapChainPanel`) and Direct2D (`DirectCoreWindow`) hosts skip ANGLE
    /// initialization completely so non-ANGLE builds run without `libEGL`/`libGLESv2`.
    ///
    /// # Panics
    /// Panics when `surface_kind == UwpSurfaceKind::AngleCoreWindow` and ANGLE cannot be loaded or
    /// no Direct3D 11 device can be created.
    pub(crate) fn initialize_platform(
        dispatcher: ComPtr<ICoreDispatcher>,
        surface_kind: UwpSurfaceKind,
    ) {
        Dispatcher::initialize_ui_thread_dispatcher(UwpDispatcherImpl::new(dispatcher));

        let graphics: Option<Arc<dyn IPlatformGraphics>> = match surface_kind {
            UwpSurfaceKind::AngleCoreWindow => {
                // ANGLE on Direct3D 11 with the device the backend creates on the first adapter
                // (feature level 11 on an Xbox Series X|S).
                match AngleWin32PlatformGraphicsFactory::try_create(None, None) {
                    Some(AnglePlatformGraphics::D3D11(graphics)) => {
                        uwp_log::info(&format!(
                            "ANGLE on Direct3D 11 (adapter {:?})",
                            graphics.adapter_luid()
                        ));
                        Some(Arc::new(graphics))
                    }
                    Some(AnglePlatformGraphics::D3D9(_)) => {
                        panic!("ANGLE gave Direct3D 9, which the host does not render with")
                    }
                    None => panic!(
                        "ANGLE on Direct3D 11 is not available (the reason is logged above); the host has no other renderer for AngleCoreWindow. \
                         Is the feature `angle` of ferroui-uwp on?"
                    ),
                }
            }
            UwpSurfaceKind::CompositionSwapChainPanel | UwpSurfaceKind::DirectCoreWindow => {
                uwp_log::info(&format!(
                    "platform graphics: native surface ({surface_kind:?}), skipping ANGLE D3D11"
                ));
                None
            }
        };

        // Match the live HDMI display refresh rate when exposed (e.g. 120 Hz on Xbox Series X),
        // falling back cleanly to 60 FPS on desktop Windows or non-HDMI displays.
        let hdmi = current_hdmi_mode_summary();
        let render_fps = render_fps_from_refresh_hz(hdmi.map(|mode| mode.refresh_hz));
        if let Some(mode) = hdmi {
            uwp_log::info(&format!(
                "HDMI mode: {}x{} @ {:.2} Hz ({} bpp, hdr10={}) -> render loop {} FPS",
                mode.width,
                mode.height,
                mode.refresh_hz,
                mode.bits_per_pixel,
                mode.hdr10_supported,
                render_fps
            ));
        } else {
            uwp_log::info(&format!(
                "HDMI mode unavailable -> render loop {render_fps} FPS"
            ));
        }

        register_platform_services(render_fps, graphics);
    }

    /// Creates the top-level of the view over the surface of the window: the
    /// host gives it to the lifetime.
    pub(crate) type UwpTopLevelFactory = Box<dyn Fn() -> Rc<SwapChainTopLevelImpl>>;

    /// The lifetime of an application on the host: one view, the top-level
    /// over the window, which shows the main view.
    pub struct UwpLifetime {
        this: Weak<UwpLifetime>,
        create_top_level: UwpTopLevelFactory,
        top_level_impl: RefCell<Option<Rc<SwapChainTopLevelImpl>>>,
        top_level: RefCell<Option<Ref<EmbeddableControlRoot>>>,
        main_view: RefCell<Option<Ref<Control>>>,
        /// Whether the top-level renders: the window is visible and the
        /// application is not suspended.
        rendering: Cell<bool>,
        /// Whether the window is activated (`CoreWindow.Activated` with a
        /// state other than `Deactivated`): it has the input.
        window_activated: Cell<bool>,
        /// Whether the root has the input: rendering and activated.
        input_active: Cell<bool>,
        /// Whether the root has had the input once (the log of the focus
        /// after start).
        was_input_active: Cell<bool>,
        cts: CancellationToken,
        exit_code: Cell<i32>,
        startup: HandlerList<dyn Fn(&ControlledApplicationLifetimeStartupEventArgs)>,
        exit: HandlerList<dyn Fn(&ControlledApplicationLifetimeExitEventArgs)>,
        active_changed: HandlerList<dyn Fn(bool)>,
        input_active_changed: HandlerList<dyn Fn(bool)>,
        key_input: HandlerList<dyn Fn(&KeyInput)>,
        gamepads: RefCell<Option<GamepadSource>>,
        gamepad_reading: HandlerList<GamepadHandler>,
        gamepads_closed: Cell<bool>,
    }

    type GamepadHandler = dyn Fn(&UwpLifetime, &[GamepadState]);

    impl UwpLifetime {
        pub(crate) fn new(create_top_level: UwpTopLevelFactory) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                create_top_level,
                top_level_impl: RefCell::new(None),
                top_level: RefCell::new(None),
                main_view: RefCell::new(None),
                rendering: Cell::new(true),
                window_activated: Cell::new(false),
                input_active: Cell::new(false),
                was_input_active: Cell::new(false),
                cts: CancellationToken::new(),
                exit_code: Cell::new(0),
                startup: HandlerList::new(),
                exit: HandlerList::new(),
                active_changed: HandlerList::new(),
                input_active_changed: HandlerList::new(),
                key_input: HandlerList::new(),
                gamepads: RefCell::new(None),
                gamepad_reading: HandlerList::new(),
                gamepads_closed: Cell::new(false),
            })
        }

        /// The token that is cancelled when the application shuts down.
        pub fn token(&self) -> CancellationToken {
            self.cts.clone()
        }

        pub fn exit_code(&self) -> i32 {
            self.exit_code.get()
        }

        pub(crate) fn start(&self, args: &[String]) {
            let e = ControlledApplicationLifetimeStartupEventArgs::new(args.iter().cloned());
            for (_, handler) in self.startup.snapshot().iter() {
                handler(&e);
            }
        }

        fn subscribe<F: ?Sized + 'static>(
            &self,
            select: fn(&Self) -> &HandlerList<F>,
            handler: Rc<F>,
        ) -> Rc<dyn IDisposable> {
            let token = select(self).add(handler);
            let weak = self.this.clone();
            Disposable::create(move || {
                if let Some(this) = weak.upgrade() {
                    select(&this).remove(token);
                }
            })
        }

        /// The top-level of the swap chain implementation, once it exists.
        pub(crate) fn top_level_impl(&self) -> Option<Rc<SwapChainTopLevelImpl>> {
            self.top_level_impl.borrow().clone()
        }

        /// The input root of the hosted `EmbeddableControlRoot`, once it exists.
        pub(crate) fn input_root(&self) -> Option<Rc<dyn IInputRoot>> {
            self.top_level
                .borrow()
                .as_ref()
                .map(|root| root.input_root())
        }

        fn ensure_top_level(&self) -> Ref<EmbeddableControlRoot> {
            if let Some(top_level) = self.top_level.borrow().clone() {
                return top_level;
            }

            let top_level_impl = (self.create_top_level)();
            *self.top_level_impl.borrow_mut() = Some(top_level_impl.clone());
            let platform_impl: Rc<dyn ITopLevelImpl> = top_level_impl;
            let top_level = EmbeddableControlRoot::with_impl(platform_impl);
            top_level.prepare();
            if self.rendering.get() {
                top_level.start_rendering();
            }
            *self.top_level.borrow_mut() = Some(top_level.clone());

            let scope: Ref<InputElement> = top_level.clone().upcast();
            top_level.focus_manager().set_focus_scope(&scope);
            top_level
        }

        /// Whether the window is visible and the application is not suspended.
        pub fn is_active(&self) -> bool {
            self.rendering.get()
        }

        /// Subscribes to changes in [`is_active`](Self::is_active) (window
        /// visibility and suspension/resumption). The handler runs on the UI
        /// thread; dispose the subscription before what it uses goes.
        pub fn active_changed(&self, handler: Rc<dyn Fn(bool)>) -> Rc<dyn IDisposable> {
            self.subscribe(|this| &this.active_changed, handler)
        }

        /// Whether the root has the input: the window is activated, visible,
        /// and the application is not suspended. On an Xbox the window is
        /// deactivated while the guide or a system dialog is over it.
        pub fn is_input_active(&self) -> bool {
            self.input_active.get()
        }

        /// Subscribes to changes in [`is_input_active`](Self::is_input_active).
        /// When it becomes false, a key that is down may never report its
        /// key-up: an application that shows the pressed keys clears them.
        pub fn input_active_changed(&self, handler: Rc<dyn Fn(bool)>) -> Rc<dyn IDisposable> {
            self.subscribe(|this| &this.input_active_changed, handler)
        }

        /// Subscribes to the key events of the window (every
        /// `CoreWindow.KeyDown` and `KeyUp` while the application is visible,
        /// the gamepad's buttons included), raised on the UI thread after the
        /// framework has had them.
        pub fn key_input(&self, handler: Rc<dyn Fn(&KeyInput)>) -> Rc<dyn IDisposable> {
            self.subscribe(|this| &this.key_input, handler)
        }

        /// Opts into Gamepad polling on the UI thread. Call after platform
        /// initialization. The source is otherwise left uninitialized.
        pub fn enable_gamepad_input(&self) -> Result<(), HResult> {
            if self.gamepads_closed.get() {
                return Err(HResult::OBJECTDISPOSED);
            }
            if self.gamepads.borrow().is_some() {
                return Ok(());
            }
            self.gamepads.replace(Some(GamepadSource::new()?));
            self.refresh_gamepads();
            Ok(())
        }

        /// Subscribes on the UI thread to changed snapshots of the current
        /// controller list, with an empty snapshot on last disconnect.
        /// Subscribe before enabling input to receive the initial snapshot.
        pub fn gamepad_reading(&self, handler: Rc<GamepadHandler>) -> Rc<dyn IDisposable> {
            self.subscribe(|this| &this.gamepad_reading, handler)
        }

        /// Reads of the controllers per second over the last completed window
        /// of roughly one second: 12.5 while they rest (the idle timer), up to
        /// the frame rate while input changes. Frames requested for other
        /// reasons do not read them while they rest. Zero while inactive or
        /// before the first window.
        pub fn gamepad_reading_rate(&self) -> f64 {
            self.gamepads
                .borrow()
                .as_ref()
                .map_or(0.0, GamepadSource::reading_rate)
        }

        /// Sets the four motors of a controller from the latest snapshot.
        /// Indices are valid until a topology change. A deactivated window
        /// cannot start vibration.
        pub fn set_vibration(&self, index: usize, motors: GamepadMotors) -> Result<(), HResult> {
            if !self.is_input_active() {
                return Err(HResult::INVALIDOPERATION);
            }
            self.gamepads
                .borrow()
                .as_ref()
                .ok_or(HResult::INVALIDOPERATION)?
                .set_vibration(index, motors)
        }

        pub(crate) fn refresh_gamepads(&self) {
            if !self.is_active() {
                return;
            }
            let result = self.gamepads.borrow().as_ref().map(GamepadSource::refresh);
            match result {
                Some(Ok(0)) => self.raise_gamepad_reading(&[]),
                Some(Err(error)) => uwp_log::warn(&format!("Enumerating Gamepads failed: {error}")),
                _ => {}
            }
        }

        pub(crate) fn poll_gamepads(&self, from_frame: bool) -> bool {
            let readings = self
                .gamepads
                .borrow()
                .as_ref()
                .and_then(|pads| pads.poll(from_frame));
            if let Some(readings) = readings {
                self.raise_gamepad_reading(&readings);
                !self.gamepads_closed.get() && self.is_active()
            } else {
                false
            }
        }

        fn raise_gamepad_reading(&self, readings: &[GamepadState]) {
            for (_, handler) in self.gamepad_reading.snapshot().iter() {
                if self.gamepads_closed.get() || !self.is_active() {
                    break;
                }
                handler(self, readings);
            }
        }

        pub(crate) fn close_gamepads(&self) {
            self.gamepads_closed.set(true);
            self.gamepads.borrow_mut().take();
        }

        /// Raises a key event of the window to the application.
        pub(crate) fn raise_key_input(&self, input: &KeyInput) {
            // A key event means the window has the input, should its
            // activation not have been reported.
            if self.cts.is_cancelled() {
                return;
            }
            if !self.window_activated.get() {
                self.set_window_activated(true);
            }
            for (_, handler) in self.key_input.snapshot().iter() {
                handler(input);
            }
        }

        /// The window is activated or deactivated (`CoreWindow.Activated`).
        pub(crate) fn set_window_activated(&self, activated: bool) {
            if self.window_activated.replace(activated) != activated {
                uwp_log::info(if activated {
                    "the window is activated"
                } else {
                    "the window is deactivated"
                });
            }
            self.update_input_active();
        }

        fn update_input_active(&self) {
            let input_active = self.window_activated.get() && self.rendering.get();
            if self.input_active.replace(input_active) == input_active {
                return;
            }
            uwp_log::info(if input_active {
                "the root is active: the window is activated and visible"
            } else {
                "the root is inactive"
            });
            if !input_active && self.gamepads.borrow().is_some() {
                uwp_gamepad::stop_vibration();
            }
            if self.cts.is_cancelled() {
                return;
            }
            for (_, handler) in self.input_active_changed.snapshot().iter() {
                handler(input_active);
            }
            if input_active && !self.was_input_active.replace(true) {
                // After what the activation posts (an application's first
                // focus): the element that has the focus after start.
                let weak = self.this.clone();
                Dispatcher::ui_thread().post_local(
                    move || {
                        if let Some(this) = weak.upgrade() {
                            this.log_focus("after start");
                        }
                    },
                    DispatcherPriority::BACKGROUND,
                );
            }
        }

        /// Logs the element that has the focus in the root, whether it shows
        /// its focus (`:focus-visible`) and the adorners of the layer that
        /// draws its focus visual, with their clips.
        pub(crate) fn log_focus(&self, when: &str) {
            let Some(top_level) = self.top_level.borrow().clone() else {
                uwp_log::info(&format!("focus {when}: no root"));
                return;
            };
            let Some(focused) = top_level.focus_manager().get_focused_element() else {
                uwp_log::info(&format!("focus {when}: nothing has the focus"));
                return;
            };
            let name = focused.name().unwrap_or_default();
            let type_name = focused.get_type().name();
            let visible = focused.classes().contains(":focus-visible");
            let adorners = AdornerLayer::get_adorner_layer(&focused).map(|layer| {
                layer
                    .children()
                    .snapshot()
                    .iter()
                    .map(|adorner| {
                        let offset = adorner
                            .render_transform()
                            .map(|transform| transform.value())
                            .map(|matrix| (matrix.m31, matrix.m32));
                        // A clip cuts a ring that lies outside its element
                        // (`AdornerLayer.IsClipEnabled`).
                        let clip = adorner.clip().map(|clip| clip.bounds());
                        format!("{:?} at {offset:?}, clip {clip:?}", adorner.bounds())
                    })
                    .collect::<Vec<_>>()
            });
            uwp_log::info(&format!(
                "focus {when}: {type_name} `{name}`, focus-visible {visible}, focus adorners {adorners:?}"
            ));
        }

        /// Starts or stops the rendering of the top-level: stopped while the
        /// window is hidden and while the application is suspended.
        pub(crate) fn set_rendering(&self, rendering: bool) {
            if self.rendering.replace(rendering) == rendering {
                return;
            }
            if !rendering {
                if let Some(pads) = self.gamepads.borrow().as_ref() {
                    pads.pause();
                }
            }
            let top_level = self.top_level.borrow().clone();
            if let Some(top_level) = top_level {
                if rendering {
                    top_level.start_rendering();
                    top_level.invalidate_visual();
                } else {
                    top_level.stop_rendering();
                }
            }
            uwp_log::info(if rendering {
                "rendering resumes"
            } else {
                "rendering stops"
            });
            // After the shutdown the application's handlers are not called:
            // what they use may be gone (the exit handlers dispose it).
            if self.cts.is_cancelled() {
                return;
            }
            for (_, handler) in self.active_changed.snapshot().iter() {
                handler(rendering);
            }
            self.update_input_active();
            if rendering {
                self.refresh_gamepads();
            }
        }

        /// The window has the size `size` in effective pixels.
        pub(crate) fn resize(&self, size: Size) {
            if let Some(top_level_impl) = self.top_level_impl() {
                top_level_impl.set_client_size(size);
            }
        }

        /// The display has the scale `scaling` (physical pixels per
        /// effective pixel).
        pub(crate) fn set_scaling(&self, scaling: f64) {
            if let Some(top_level_impl) = self.top_level_impl() {
                top_level_impl.set_render_scaling(scaling);
            }
        }

        /// Stops the top-level and lets it go: the end of the application.
        pub(crate) fn tear_down(&self) {
            let top_level = self.top_level.borrow_mut().take();
            if let Some(top_level) = top_level {
                top_level.stop_rendering();
                top_level.dispose();
            }
            self.top_level_impl.borrow_mut().take();
            self.main_view.borrow_mut().take();
        }
    }

    impl IApplicationLifetime for UwpLifetime {
        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_controlled_application_lifetime(
            &self,
        ) -> Option<&dyn IControlledApplicationLifetime> {
            Some(self)
        }

        fn as_single_view_application_lifetime(
            &self,
        ) -> Option<&dyn ISingleViewApplicationLifetime> {
            Some(self)
        }

        fn as_single_top_level_application_lifetime(
            &self,
        ) -> Option<&dyn ISingleTopLevelApplicationLifetime> {
            Some(self)
        }
    }

    impl IControlledApplicationLifetime for UwpLifetime {
        fn startup(
            &self,
            handler: Rc<dyn Fn(&ControlledApplicationLifetimeStartupEventArgs)>,
        ) -> Subscription {
            Subscription::new(self.subscribe(|this| &this.startup, handler))
        }

        fn exit(
            &self,
            handler: Rc<dyn Fn(&ControlledApplicationLifetimeExitEventArgs)>,
        ) -> Subscription {
            Subscription::new(self.subscribe(|this| &this.exit, handler))
        }

        /// Raises the exit and ends the loop of the dispatcher; the host
        /// then stops the framework and ends the process with the code.
        fn shutdown(&self, exit_code: i32) {
            if self.cts.is_cancelled() {
                return;
            }
            self.close_gamepads();
            self.exit_code.set(exit_code);
            let e = ControlledApplicationLifetimeExitEventArgs::new(exit_code);
            for (_, handler) in self.exit.snapshot().iter() {
                handler(&e);
            }
            self.exit_code.set(e.application_exit_code());
            self.cts.cancel();
        }
    }

    impl ISingleViewApplicationLifetime for UwpLifetime {
        fn main_view(&self) -> Option<Ref<Control>> {
            self.main_view.borrow().clone()
        }

        fn set_main_view(&self, value: Option<Ref<Control>>) {
            let top_level = self.ensure_top_level();
            *self.main_view.borrow_mut() = value.clone();
            top_level.set_content(value.map(Control::boxed));
        }
    }

    impl ISingleTopLevelApplicationLifetime for UwpLifetime {
        fn top_level(&self) -> Option<Ref<TopLevel>> {
            Some(self.ensure_top_level().upcast())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::services::register_platform_services;
    use super::*;
    use ferroui_base::platform::surfaces::IPlatformRenderSurface;
    use ferroui_base::platform::{
        IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
    };
    use ferroui_base::reactive::{Disposable, IDisposable};
    use ferroui_base::rendering::composition::Compositor;
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::embedding::EmbeddableControlRoot;
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_controls::presentation_source::IRendererFactory;
    use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::any::{Any, TypeId};
    use std::rc::Rc;
    use std::sync::Arc;

    struct DummySurface;

    impl IPlatformRenderSurface for DummySurface {
        fn try_get_surface_kind(&self, _kind: TypeId) -> Option<Rc<dyn Any>> {
            None
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    struct DummyGraphicsContext;

    impl IOptionalFeatureProvider for DummyGraphicsContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IPlatformGraphicsContext for DummyGraphicsContext {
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

    struct DummyPlatformGraphics;

    impl IPlatformGraphics for DummyPlatformGraphics {
        fn uses_shared_context(&self) -> bool {
            true
        }

        fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
            Rc::new(DummyGraphicsContext)
        }

        fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
            Rc::new(DummyGraphicsContext)
        }
    }

    fn start_without_renderer_factory() -> UnitTestApplicationScope {
        let app = UnitTestApplication::start(
            TestServices::focusable_window().with_render_interface(
                ferroui_base::rendering::testing::MockPlatformRenderInterface::new(
                    Default::default(),
                ),
            ),
        );
        // Hide the unit-test NullRenderer factory so EmbeddableControlRoot resolves the
        // Compositor bound by the UWP host, matching production startup on Xbox.
        FerroLocator::current_mutable()
            .bind::<dyn IRendererFactory>()
            .to_func(|| None);
        app
    }

    #[test]
    fn render_fps_matches_hdmi_refresh_rate_with_safe_clamping() {
        assert_eq!(render_fps_from_refresh_hz(None), DEFAULT_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(0.0)), DEFAULT_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(-60.0)), DEFAULT_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(f64::NAN)), DEFAULT_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(f64::INFINITY)), DEFAULT_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(24.0)), MIN_RENDER_FPS);
        assert_eq!(render_fps_from_refresh_hz(Some(59.94)), 60);
        assert_eq!(render_fps_from_refresh_hz(Some(60.0)), 60);
        assert_eq!(render_fps_from_refresh_hz(Some(119.88)), 120);
        assert_eq!(render_fps_from_refresh_hz(Some(120.0)), 120);
        assert_eq!(render_fps_from_refresh_hz(Some(144.0)), 144);
        assert_eq!(render_fps_from_refresh_hz(Some(360.0)), MAX_RENDER_FPS);
    }

    #[test]
    fn register_platform_services_binds_compositor_with_cloned_angle_graphics() {
        let _app = start_without_renderer_factory();
        let graphics: Arc<dyn IPlatformGraphics> = Arc::new(DummyPlatformGraphics);

        register_platform_services(DEFAULT_RENDER_FPS, Some(graphics.clone()));

        let bound_graphics = FerroLocator::current()
            .get_service::<Arc<dyn IPlatformGraphics>>()
            .expect("ANGLE path must bind IPlatformGraphics");
        assert!(Arc::ptr_eq(&*bound_graphics, &graphics));

        let compositor = FerroLocator::current()
            .get_service::<Compositor>()
            .expect("UWP host must bind a Compositor");
        let compositor_graphics = compositor
            .platform_graphics()
            .expect("ANGLE compositor must receive the cloned IPlatformGraphics");
        assert!(Arc::ptr_eq(&compositor_graphics, &graphics));
        assert!(!compositor.use_ui_thread_for_synchronous_commits());
        assert!(!compositor.renders_on_render_thread());

        let top_level_impl: Rc<dyn ITopLevelImpl> =
            SwapChainTopLevelImpl::new(Arc::new(DummySurface));
        let root = EmbeddableControlRoot::with_impl(top_level_impl);
        root.prepare();
        root.dispose();
    }

    #[test]
    fn register_platform_services_binds_compositor_without_platform_graphics_for_native_surfaces() {
        let _app = start_without_renderer_factory();

        register_platform_services(120, None);

        assert!(
            FerroLocator::current()
                .get_service::<Arc<dyn IPlatformGraphics>>()
                .is_none(),
            "native surface paths (Direct2D / ProGPU) must not bind ANGLE IPlatformGraphics"
        );

        let compositor = FerroLocator::current()
            .get_service::<Compositor>()
            .expect("UWP host must bind a Compositor for native surface renderers");
        assert!(compositor.platform_graphics().is_none());
        assert!(!compositor.use_ui_thread_for_synchronous_commits());
        assert!(!compositor.renders_on_render_thread());

        let top_level_impl: Rc<dyn ITopLevelImpl> =
            SwapChainTopLevelImpl::new(Arc::new(DummySurface));
        let root = EmbeddableControlRoot::with_impl(top_level_impl);
        root.prepare();
        root.dispose();
    }
}
