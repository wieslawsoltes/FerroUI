//! The `WebView2` control.

use crate::core_web_view2::{run_script, CoreWebView2, PendingScripts};
use crate::engine::{
    CoreWebView2EnvironmentOptions, CoreWebView2WebErrorStatus, IWebViewEngine,
    IWebViewEngineEvents, IWebViewEngineFactory, WebViewAirspaceMode, WebViewCapabilities,
    WebViewError, WebViewNavigation,
};
use crate::engines;
use crate::frames::{
    FramePath, IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent,
    WebViewPointerEventKind, WebViewViewport,
};
use crate::event_args::{
    CoreWebView2InitializedEventArgs, NavigationCompletedEventArgs, NavigationStartingEventArgs,
    NewWindowRequestedEventArgs, WebMessageReceivedEventArgs,
};
use crate::json;
use ferroui_base::input::{
    Cursor, FocusChangedEventArgs, InputElement, InputElementImpl, InputElementImplExt,
    KeyEventArgs, MouseButton, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerWheelEventArgs,
    StandardCursorType, TextInputEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, ferro_property,
    instantiate, DirectProperty, FerroLocator, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, LocatorExtensions, PixelSize, Rect, Ref, Size,
    StyledElementImpl, StyledProperty, Vector, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_controls::platform::IPlatformHandle;
use ferroui_controls::{
    ControlImpl, NativeControlHost, NativeControlHostImpl, NativeControlHostImplExt, TopLevel,
};
use ferroui_media::MediaSubscription;
use ferroui_media_controls::TexturePresenter;
use ferroui_system::events::Event;
use ferroui_system::task::{Shared, SharedSender};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

/// What the control was last told to show, shown again by a new engine.
#[derive(Clone)]
enum Content {
    Uri(String),
    Html(String),
}

/// A command given before the engine was ready.
enum Command {
    Show(Content),
    Reload,
    Stop,
    GoBack,
    GoForward,
    Script(u64, String),
    PostJson(String),
}

/// A web page in a native view of the platform.
#[repr(C)]
pub struct WebView2 {
    base: NativeControlHost,
    engine: RefCell<Option<Rc<dyn IWebViewEngine>>>,
    core: RefCell<Option<Rc<CoreWebView2>>>,
    is_ready: Cell<bool>,
    /// Why the engine of this attachment could not be started.
    failure: RefCell<Option<WebViewError>>,
    waiters: RefCell<Vec<SharedSender<Result<Rc<CoreWebView2>, WebViewError>>>>,
    commands: RefCell<Vec<Command>>,
    scripts: Rc<PendingScripts>,
    content: RefCell<Option<Content>>,
    /// The engine is reporting the address: the change of `Source` is not a new navigation.
    is_syncing_source: Cell<bool>,
    can_go_back: Cell<bool>,
    can_go_forward: Cell<bool>,
    core_web_view2_initialized: Event<CoreWebView2InitializedEventArgs>,
    navigation_starting: Event<NavigationStartingEventArgs>,
    navigation_completed: Event<NavigationCompletedEventArgs>,
    web_message_received: Event<WebMessageReceivedEventArgs>,
    /// The navigations a handler canceled: their completion was reported when they were
    /// canceled, so the engine's own report of them is not raised again.
    canceled_navigations: RefCell<HashSet<u64>>,
    status_bar_text: RefCell<String>,
    status_bar_text_changed: Event<String>,
    new_window_requested: Event<NewWindowRequestedEventArgs>,
    options: RefCell<CoreWebView2EnvironmentOptions>,
    /// The airspace mode of the engine of this attachment.
    effective_airspace_mode: Cell<WebViewAirspaceMode>,
    /// The GPU frame path of the engine, in the `GpuSurface` and `Offscreen` modes.
    frame_path: RefCell<Option<FramePath>>,
    /// The subscriptions of the frame path: the frames shown, the visibility and the scale.
    frame_subscriptions: RefCell<Vec<Subscription>>,
    frame_presented: RefCell<Option<MediaSubscription>>,
}

ferro_class!(WebView2: NativeControlHost);
ferro_class_info!(WebView2 { new: WebView2::new });
ferro_impl_classes!(WebView2: StyledElementImpl, InteractiveImpl, ControlImpl);

ferro_properties! { impl WebView2 {
    ferro_property!(
        /// Defines the `Source` property.
        pub fn source_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<WebView2, _>("Source", None)
        }
    );

    ferro_property!(
        /// Defines the `AirspaceMode` property: how the page is composed with FerroUI, from the
        /// next time the control is attached. A mode the engine does not support falls back to
        /// `Embedded` ([`WebView2::effective_airspace_mode`]).
        pub fn airspace_mode_property() -> StyledProperty<WebViewAirspaceMode> {
            FerroProperty::register::<WebView2, _>("AirspaceMode", WebViewAirspaceMode::Embedded)
        }
    );

    ferro_property!(
        /// Defines the `CanGoBack` property.
        pub fn can_go_back_property() -> DirectProperty<WebView2, bool> {
            FerroProperty::register_direct::<WebView2, _>(
                "CanGoBack",
                |o| o.can_go_back(),
                None,
                false,
            )
        }
    );

    ferro_property!(
        /// Defines the `CanGoForward` property.
        pub fn can_go_forward_property() -> DirectProperty<WebView2, bool> {
            FerroProperty::register_direct::<WebView2, _>(
                "CanGoForward",
                |o| o.can_go_forward(),
                None,
                false,
            )
        }
    );
}}

impl WebView2 {
    fn static_constructor() {
        // In the frame modes the page is not a native view: the input method composes into the
        // page while an editable element of it has the focus.
        InputElement::text_input_method_client_requested_event()
            .add_class_handler::<WebView2>(|view, e| {
                let client = view
                    .frame_path
                    .borrow()
                    .as_ref()
                    .filter(|path| path.text_client.is_editing())
                    .map(|path| path.text_client.clone());
                if let Some(client) = client {
                    e.set_client(Some(client));
                }
            })
            .detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: NativeControlHost::construct(),
            engine: RefCell::new(None),
            core: RefCell::new(None),
            is_ready: Cell::new(false),
            failure: RefCell::new(None),
            waiters: RefCell::new(Vec::new()),
            commands: RefCell::new(Vec::new()),
            scripts: Rc::new(PendingScripts::default()),
            content: RefCell::new(None),
            is_syncing_source: Cell::new(false),
            can_go_back: Cell::new(false),
            can_go_forward: Cell::new(false),
            core_web_view2_initialized: Event::new(),
            navigation_starting: Event::new(),
            navigation_completed: Event::new(),
            web_message_received: Event::new(),
            canceled_navigations: RefCell::new(HashSet::new()),
            status_bar_text: RefCell::new(String::new()),
            status_bar_text_changed: Event::new(),
            new_window_requested: Event::new(),
            options: RefCell::new(CoreWebView2EnvironmentOptions::default()),
            effective_airspace_mode: Cell::new(WebViewAirspaceMode::Embedded),
            frame_path: RefCell::new(None),
            frame_subscriptions: RefCell::new(Vec::new()),
            frame_presented: RefCell::new(None),
        }
    }

    /// Creates a web view.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The address of the document.
    pub fn source(&self) -> Option<String> {
        self.get_value(Self::source_property())
    }

    /// Goes to an address.
    pub fn set_source(&self, value: Option<String>) {
        self.set_value(Self::source_property(), value);
    }

    /// Whether the history has a document before this one.
    pub fn can_go_back(&self) -> bool {
        self.can_go_back.get()
    }

    /// Whether the history has a document after this one.
    pub fn can_go_forward(&self) -> bool {
        self.can_go_forward.get()
    }

    /// The commands of the engine, once it is ready.
    pub fn core_web_view2(&self) -> Option<Rc<CoreWebView2>> {
        self.is_ready
            .get()
            .then(|| self.core.borrow().clone())
            .flatten()
    }

    /// Raised when the engine is ready or could not be started.
    pub fn core_web_view2_initialized(&self) -> &Event<CoreWebView2InitializedEventArgs> {
        &self.core_web_view2_initialized
    }

    /// Raised before a navigation starts; a handler can cancel it.
    pub fn navigation_starting(&self) -> &Event<NavigationStartingEventArgs> {
        &self.navigation_starting
    }

    /// Raised when a navigation ended.
    pub fn navigation_completed(&self) -> &Event<NavigationCompletedEventArgs> {
        &self.navigation_completed
    }

    /// Raised when the page posts a message.
    pub fn web_message_received(&self) -> &Event<WebMessageReceivedEventArgs> {
        &self.web_message_received
    }

    /// Raised when the status text changes (`StatusBarTextChanged`), with the new text.
    pub fn status_bar_text_changed(&self) -> &Event<String> {
        &self.status_bar_text_changed
    }

    /// The status text of the page (`StatusBarText`): the address of the link under the
    /// pointer, or a message of the page; empty when there is none, and always on an engine that
    /// does not report it.
    pub fn status_bar_text(&self) -> String {
        self.status_bar_text.borrow().clone()
    }

    /// Raised when the page asks for a new window (`NewWindowRequested`). Unhandled, the web view
    /// shows the address itself.
    pub fn new_window_requested(&self) -> &Event<NewWindowRequestedEventArgs> {
        &self.new_window_requested
    }

    /// How the page is composed with FerroUI.
    pub fn airspace_mode(&self) -> WebViewAirspaceMode {
        self.get_value(Self::airspace_mode_property())
    }

    /// Sets how the page is composed with FerroUI, from the next attachment.
    pub fn set_airspace_mode(&self, value: WebViewAirspaceMode) {
        self.set_value(Self::airspace_mode_property(), value);
    }

    /// The airspace mode of the engine of this attachment: the requested mode when the engine
    /// supports it, else `Embedded`.
    pub fn effective_airspace_mode(&self) -> WebViewAirspaceMode {
        self.effective_airspace_mode.get()
    }

    /// The options of the engine (the proxy of this web view, the folder of its profile), used
    /// from the next time the control is attached.
    pub fn environment_options(&self) -> CoreWebView2EnvironmentOptions {
        self.options.borrow().clone()
    }

    /// Sets the options of the engine, from the next attachment.
    pub fn set_environment_options(&self, options: CoreWebView2EnvironmentOptions) {
        *self.options.borrow_mut() = options;
    }

    /// What the engine can do: the running engine's capabilities, else those of the factory
    /// that would make it, else none beyond the common commands.
    pub fn capabilities(&self) -> WebViewCapabilities {
        if let Some(engine) = self.engine.borrow().as_ref() {
            return engine.capabilities();
        }
        Self::factory().map_or_else(WebViewCapabilities::default, |factory| {
            factory.capabilities()
        })
    }

    /// Takes a PNG snapshot of the visible part of the page (`CapturePreviewAsync`). The task ends
    /// with an error when the engine is not ready or takes no snapshots.
    pub fn capture_preview_async(&self) -> Shared<Result<Vec<u8>, WebViewError>> {
        let engine = self
            .is_ready
            .get()
            .then(|| self.engine.borrow().clone())
            .flatten();
        let Some(engine) = engine else {
            let error = self
                .failure
                .borrow()
                .clone()
                .unwrap_or(WebViewError::Unavailable(
                    "the web engine is not ready".to_owned(),
                ));
            return Shared::ready(Err(error));
        };
        let (sender, task) = Shared::channel();
        engine.capture_preview(Box::new(move |result| sender.send(result)));
        task
    }

    /// Goes to an address (`CoreWebView2.Navigate`).
    pub fn navigate(&self, uri: &str) {
        self.set_source(Some(uri.to_owned()));
    }

    /// The engine, once it is ready. The task waits for the control to be attached to a window.
    pub fn ensure_core_web_view2_async(&self) -> Shared<Result<Rc<CoreWebView2>, WebViewError>> {
        if let Some(core) = self.core_web_view2() {
            return Shared::ready(Ok(core));
        }
        if let Some(error) = self.failure.borrow().clone() {
            return Shared::ready(Err(error));
        }
        let (sender, task) = Shared::channel();
        self.waiters.borrow_mut().push(sender);
        task
    }

    /// Shows a document given as text.
    pub fn navigate_to_string(&self, html: &str) {
        let content = Content::Html(html.to_owned());
        *self.content.borrow_mut() = Some(content.clone());
        self.command(Command::Show(content));
    }

    /// Loads the document again.
    pub fn reload(&self) {
        self.command(Command::Reload);
    }

    /// Stops what is loading.
    pub fn stop(&self) {
        self.command(Command::Stop);
    }

    /// Goes back in the history.
    pub fn go_back(&self) {
        self.command(Command::GoBack);
    }

    /// Goes forward in the history.
    pub fn go_forward(&self) {
        self.command(Command::GoForward);
    }

    /// Runs a script in the document; the task ends with its result as JSON. Before the engine
    /// is ready the script waits for it.
    pub fn execute_script_async(&self, script: &str) -> Shared<Result<String, WebViewError>> {
        let (id, task) = self.scripts.add();
        self.command(Command::Script(id, script.to_owned()));
        task
    }

    /// Sends the page a message given as JSON.
    pub fn post_web_message_as_json(&self, json: &str) {
        self.command(Command::PostJson(json.to_owned()));
    }

    /// Sends the page a string.
    pub fn post_web_message_as_string(&self, text: &str) {
        self.post_web_message_as_json(&json::quote(text));
    }

    /// Runs a command now, or keeps it for the engine. Of the documents to show, the last wins.
    fn command(&self, command: Command) {
        let failure = self.failure.borrow().clone();
        if let Some(error) = failure {
            // Nothing will run it until the next attachment; a script must not wait for that.
            if let Command::Script(id, _) = command {
                self.scripts.complete(id, Err(error));
            }
            return;
        }
        let engine = self
            .is_ready
            .get()
            .then(|| self.engine.borrow().clone())
            .flatten();
        match engine {
            Some(engine) => self.run(&engine, command),
            None => {
                let mut commands = self.commands.borrow_mut();
                if matches!(command, Command::Show(_)) {
                    commands.retain(|queued| !matches!(queued, Command::Show(_)));
                }
                commands.push(command);
            }
        }
    }

    fn run(&self, engine: &Rc<dyn IWebViewEngine>, command: Command) {
        match command {
            Command::Show(Content::Uri(uri)) => engine.navigate(&uri),
            Command::Show(Content::Html(html)) => engine.navigate_to_string(&html),
            Command::Reload => engine.reload(),
            Command::Stop => engine.stop(),
            Command::GoBack => engine.go_back(),
            Command::GoForward => engine.go_forward(),
            Command::Script(id, script) => run_script(engine, &self.scripts, id, &script),
            Command::PostJson(json) => engine.post_web_message_as_json(&json),
        }
    }

    fn factory() -> Option<Rc<dyn IWebViewEngineFactory>> {
        FerroLocator::current()
            .get_service::<dyn IWebViewEngineFactory>()
            .or_else(engines::default_factory)
    }

    fn start_engine(
        &self,
        parent: Rc<dyn IPlatformHandle>,
    ) -> Result<Rc<dyn IPlatformHandle>, WebViewError> {
        *self.failure.borrow_mut() = None;
        let factory = Self::factory().ok_or_else(|| {
            WebViewError::Unavailable("this platform has no web engine".to_owned())
        })?;
        let events: Rc<dyn IWebViewEngineEvents> = Rc::new(EngineEvents {
            owner: self.to_ref().downgrade(),
        });
        let mut options = self.options.borrow().clone();
        options.airspace_mode = self.airspace_mode();
        let supported = factory.capabilities();
        // A mode the engines of the factory do not support is not asked for.
        if !supported.airspace_modes.contains(&options.airspace_mode) {
            options.airspace_mode = WebViewAirspaceMode::Embedded;
        }
        let engine = factory.create_with_options(parent, events, &options)?;
        let mode = if engine
            .capabilities()
            .airspace_modes
            .contains(&options.airspace_mode)
        {
            options.airspace_mode
        } else {
            WebViewAirspaceMode::Embedded
        };
        self.effective_airspace_mode.set(mode);
        let control = engine.native_control();
        // In a frame mode with a frame path the page is shown in FerroUI's scene; the native view
        // stays attached (for the accessibility of the platform) and hidden.
        let producer = (mode != WebViewAirspaceMode::Embedded)
            .then(|| engine.frame_producer())
            .flatten();
        *self.engine.borrow_mut() = Some(engine);
        if let Some(producer) = producer {
            self.open_frame_path(producer);
        }
        Ok(control)
    }

    /// Whether the page is shown through the GPU frame path of its engine (in FerroUI's scene).
    pub fn is_frame_path_open(&self) -> bool {
        self.frame_path.borrow().is_some()
    }

    fn open_frame_path(&self, producer: Rc<dyn IWebViewFrameProducer>) {
        let presenter = TexturePresenter::new();
        // One device pixel of a frame is one device pixel of the window: the presenter is laid
        // out at the size of the frame it shows (`arrange_override`), and fills it.
        presenter.set_stretch(ferroui_base::media::Stretch::Fill);
        presenter.set_is_hit_test_visible(false);
        let path = FramePath::new(self, producer.clone(), presenter.clone());
        path.text_client.set_producer(&producer);
        let weak = self.to_ref().downgrade();
        *self.frame_presented.borrow_mut() = Some(presenter.frame_presented().subscribe(move |meta| {
            if let Some(view) = weak.upgrade() {
                if let Some(producer) = view.frame_producer() {
                    producer.frame_presented(meta.identity.sequence);
                }
                view.invalidate_arrange();
            }
        }));
        *self.frame_path.borrow_mut() = Some(path);
        self.visual_children().add(presenter.clone().upcast());
        self.set_clip_to_bounds(true);
        self.set_focusable(true);
        let weak = self.to_ref().downgrade();
        let visibility = self.is_effectively_visible_changed(move || {
            if let Some(view) = weak.upgrade() {
                view.update_frame_path();
            }
        });
        self.frame_subscriptions.borrow_mut().push(visibility);
        if let Some(top) = TopLevel::get_top_level(Some(self)) {
            let weak = self.to_ref().downgrade();
            let scaling = top.scaling_changed(move || {
                if let Some(view) = weak.upgrade() {
                    view.update_frame_path();
                }
            });
            self.frame_subscriptions.borrow_mut().push(scaling);
            if let Some(element) = ferroui_base::rendering::composition::ElementComposition::get_element_visual(&presenter.to_ref()) {
                let compositor = element.compositor().clone();
                let bind = |compositor: std::rc::Rc<ferroui_base::rendering::composition::Compositor>,
                            weak_view: ferroui_base::WeakRef<WebView2>| {
                    ferroui_base::threading::Dispatcher::ui_thread().spawn_local(async move {
                        let Some(interop) = compositor.try_get_composition_gpu_interop().await else {
                            return;
                        };
                        if let Some(view) = weak_view.upgrade() {
                            if let Some(path) = view.frame_path.borrow().as_ref() {
                                path.producer.configure_interop(&*interop);
                            }
                        }
                    });
                };
                bind(compositor.clone(), self.to_ref().downgrade());
                let weak_view = self.to_ref().downgrade();
                let compositor_for_event = compositor.clone();
                let context_sub = compositor.render_context_changed(move |event| {
                    if matches!(event, ferroui_base::rendering::composition::RenderContextState::Created) {
                        bind(compositor_for_event.clone(), weak_view.clone());
                    }
                });
                self.frame_subscriptions.borrow_mut().push(context_sub.into());
            }
        }
        self.update_frame_path();
        self.try_update_native_control_position();
    }

    fn close_frame_path(&self) {
        let Some(path) = self.frame_path.borrow_mut().take() else {
            return;
        };
        self.frame_subscriptions.borrow_mut().clear();
        self.frame_presented.borrow_mut().take();
        path.close();
        let presenter: Ref<Visual> = path.presenter.clone().upcast();
        self.visual_children().remove(&presenter);
        self.clear_value(ferroui_base::Visual::clip_to_bounds_property());
        self.clear_value(InputElement::focusable_property());
        self.set_cursor(None);
    }

    /// Gives the producer the size of the page and whether it is shown: called when the bounds,
    /// the scale, the visibility or the attachment change.
    fn update_frame_path(&self) {
        let path = self.frame_path.borrow();
        let Some(path) = path.as_ref() else {
            return;
        };
        let bounds = self.bounds();
        let scale = TopLevel::get_top_level(Some(self))
            .map(|top| top.render_scaling())
            .unwrap_or(1.);
        let viewport = WebViewViewport {
            size: PixelSize::new(
                (bounds.width * scale).round().max(0.) as i32,
                (bounds.height * scale).round().max(0.) as i32,
            ),
            scale,
        };
        let active = self.is_attached_to_visual_tree()
            && self.is_effectively_visible()
            && viewport.size.width > 0
            && viewport.size.height > 0;
        if active && path.viewport.get() != Some(viewport) {
            path.viewport.set(Some(viewport));
            path.producer.resize(viewport);
        }
        if path.active.replace(active) != active {
            path.producer.set_active(active);
        }
    }

    /// The engine published a frame (on the UI thread, after a coalesced wake).
    pub(crate) fn present_frames(&self) {
        let presenter = self
            .frame_path
            .borrow()
            .as_ref()
            .map(|path| path.presenter.clone());
        if let Some(presenter) = presenter {
            presenter.present_latest();
        }
    }

    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        self.frame_path
            .borrow()
            .as_ref()
            .map(|path| path.producer.clone())
    }

    /// A pointer event of the control for the page, at its position on the page.
    fn page_pointer_event(
        &self,
        kind: WebViewPointerEventKind,
        e: &PointerEventArgs,
        button: Option<MouseButton>,
        click_count: i32,
        wheel_delta: Vector,
    ) -> WebViewPointerEvent {
        let point = e.get_current_point(Some(self.as_visual()));
        let properties = point.properties;
        WebViewPointerEvent {
            kind,
            pointer_id: e.pointer().id(),
            pointer_type: e.pointer().type_(),
            position: point.position,
            button,
            is_left_button_pressed: properties.is_left_button_pressed,
            is_middle_button_pressed: properties.is_middle_button_pressed,
            is_right_button_pressed: properties.is_right_button_pressed,
            modifiers: e.key_modifiers(),
            click_count,
            wheel_delta,
            pressure: properties.pressure,
        }
    }

    fn send_pointer(&self, event: WebViewPointerEvent) -> bool {
        self.frame_producer()
            .is_some_and(|producer| producer.pointer_input(&event))
    }

    fn send_key(&self, e: &KeyEventArgs, is_down: bool) {
        let Some(producer) = self.frame_producer() else {
            return;
        };
        let event = WebViewKeyEvent {
            is_down,
            key: e.key,
            physical_key: e.physical_key,
            key_symbol: e.key_symbol.clone(),
            modifiers: e.key_modifiers,
        };
        if producer.key_input(&event) {
            e.set_handled(true);
        }
    }

    fn as_visual(&self) -> &Visual {
        self
    }

    fn engine_initialized(&self, result: Result<(), WebViewError>) {
        let Some(engine) = self.engine.borrow().clone() else {
            return;
        };
        if self.is_ready.get() {
            return;
        }
        match result {
            Ok(()) => {
                let source = self.source().unwrap_or_default();
                let core = CoreWebView2::new(engine.clone(), self.scripts.clone(), source);
                *self.core.borrow_mut() = Some(core.clone());
                self.is_ready.set(true);
                // What a former engine showed comes back, unless a newer document is queued.
                let queued_show = self
                    .commands
                    .borrow()
                    .iter()
                    .any(|command| matches!(command, Command::Show(_)));
                if !queued_show {
                    let content = self.content.borrow().clone();
                    if let Some(content) = content {
                        self.run(&engine, Command::Show(content));
                    }
                }
                // Taken first: a command or a waiter can call back into the control.
                let commands = std::mem::take(&mut *self.commands.borrow_mut());
                for command in commands {
                    self.run(&engine, command);
                }
                let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
                for waiter in waiters {
                    waiter.send(Ok(core.clone()));
                }
                self.core_web_view2_initialized
                    .raise(&CoreWebView2InitializedEventArgs { exception: None });
            }
            Err(error) => self.engine_failed(error),
        }
    }

    /// The engine could not be started: everything that waits for it is told.
    fn engine_failed(&self, error: WebViewError) {
        *self.failure.borrow_mut() = Some(error.clone());
        self.commands.borrow_mut().clear();
        self.scripts.close();
        let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        for waiter in waiters {
            waiter.send(Err(error.clone()));
        }
        self.core_web_view2_initialized
            .raise(&CoreWebView2InitializedEventArgs {
                exception: Some(error),
            });
    }

    fn close_engine(&self) {
        self.close_frame_path();
        let engine = self.engine.borrow_mut().take();
        let core = self.core.borrow_mut().take();
        self.is_ready.set(false);
        if let Some(core) = core {
            core.mark_closed();
        }
        if let Some(engine) = engine {
            engine.close();
        }
        // Commands for the closed engine are dropped; the document comes back with the next.
        self.commands
            .borrow_mut()
            .retain(|command| !matches!(command, Command::Script(..)));
        self.scripts.close();
        self.set_history(false, false);
        self.canceled_navigations.borrow_mut().clear();
        self.set_status_bar_text("");
    }

    fn set_status_bar_text(&self, text: &str) {
        if *self.status_bar_text.borrow() == text {
            return;
        }
        *self.status_bar_text.borrow_mut() = text.to_owned();
        self.status_bar_text_changed.raise(&text.to_owned());
    }

    fn set_history(&self, can_go_back: bool, can_go_forward: bool) {
        self.set_and_raise_cell(Self::can_go_back_property(), &self.can_go_back, can_go_back);
        self.set_and_raise_cell(
            Self::can_go_forward_property(),
            &self.can_go_forward,
            can_go_forward,
        );
    }

    fn engine_source_changed(&self, uri: &str) {
        if let Some(core) = self.core.borrow().as_ref() {
            core.set_source(uri);
        }
        // A document given as text keeps its place: only an address replaces it.
        if !uri.is_empty() && !uri.starts_with("about:") && !uri.starts_with("data:") {
            *self.content.borrow_mut() = Some(Content::Uri(uri.to_owned()));
            self.is_syncing_source.set(true);
            self.set_source(Some(uri.to_owned()));
            self.is_syncing_source.set(false);
        }
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for WebView2 {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Visual::bounds_property().as_property() {
            this.update_frame_path();
        }
        if change.property() == Self::source_property().as_property()
            && !this.is_syncing_source.get()
        {
            match change.get_new_value::<Option<String>>() {
                Some(uri) => {
                    let content = Content::Uri(uri);
                    *this.content.borrow_mut() = Some(content.clone());
                    this.command(Command::Show(content));
                }
                None => {
                    let mut content = this.content.borrow_mut();
                    if matches!(*content, Some(Content::Uri(_))) {
                        *content = None;
                    }
                }
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl NativeControlHostImpl for WebView2 {
    fn create_native_control_core(
        this: &Self,
        parent: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformHandle> {
        match this.start_engine(parent.clone()) {
            Ok(control) => control,
            Err(error) => {
                this.engine_failed(error);
                // The space of the control stays a native child, as with no web engine at all.
                Self::parent_create_native_control_core(this, parent)
            }
        }
    }

    fn is_native_control_shown(this: &Self) -> bool {
        this.frame_path.borrow().is_none()
    }

    fn destroy_native_control_core(this: &Self, control: Rc<dyn IPlatformHandle>) {
        // The next attachment tries again.
        *this.failure.borrow_mut() = None;
        if this.engine.borrow().is_some() {
            this.close_engine();
        } else {
            Self::parent_destroy_native_control_core(this, control);
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for WebView2 {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.update_frame_path();
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        // A detached view retires its frames at once; the engine itself ends with the native
        // view, a little later (the control may only be moving to another window).
        this.update_frame_path();
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for WebView2 {
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let path = this.frame_path.borrow();
        if let Some(path) = path.as_ref() {
            // The frame shown keeps its own size until the engine publishes one of the new size:
            // a frame is never stretched to the bounds.
            let scale = path.viewport.get().map_or(1., |viewport| viewport.scale);
            let visible = path
                .presenter
                .presented_frame()
                .map(|frame| (frame.visible.width, frame.visible.height));
            let size = crate::frames::frame_arrange_size(visible, scale, final_size);
            path.presenter.arrange(Rect::from_size(size));
        }
        final_size
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for WebView2 {
    fn on_pointer_entered(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_entered(this, e);
        this.send_pointer(this.page_pointer_event(
            WebViewPointerEventKind::Entered,
            e,
            None,
            0,
            Vector::ZERO,
        ));
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.send_pointer(this.page_pointer_event(
            WebViewPointerEventKind::Exited,
            e,
            None,
            0,
            Vector::ZERO,
        ));
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        let event =
            this.page_pointer_event(WebViewPointerEventKind::Moved, e, None, 0, Vector::ZERO);
        if this.send_pointer(event) {
            e.set_handled(true);
        }
    }

    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if this.frame_producer().is_none() {
            return;
        }
        // The page takes the focus and the pointer, as a native view would.
        this.focus();
        e.pointer().capture(Some(&this.to_ref().upcast::<InputElement>()));
        let button = e.get_current_point(None).properties.pointer_update_kind.get_mouse_button();
        let event = this.page_pointer_event(
            WebViewPointerEventKind::Pressed,
            e,
            Some(button),
            e.click_count(),
            Vector::ZERO,
        );
        this.send_pointer(event);
        e.set_handled(true);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if this.frame_producer().is_none() {
            return;
        }
        let event = this.page_pointer_event(
            WebViewPointerEventKind::Released,
            e,
            Some(e.initial_press_mouse_button()),
            0,
            Vector::ZERO,
        );
        this.send_pointer(event);
        e.pointer().capture(None);
        e.set_handled(true);
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        if let Some(producer) = this.frame_producer() {
            producer.pointer_input(&WebViewPointerEvent {
                kind: WebViewPointerEventKind::CaptureLost,
                pointer_id: e.pointer().id(),
                pointer_type: e.pointer().type_(),
                position: ferroui_base::Point::default(),
                button: None,
                is_left_button_pressed: false,
                is_middle_button_pressed: false,
                is_right_button_pressed: false,
                modifiers: Default::default(),
                click_count: 0,
                wheel_delta: Vector::ZERO,
                pressure: 0.,
            });
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        let event =
            this.page_pointer_event(WebViewPointerEventKind::Wheel, e, None, 0, e.delta());
        if this.send_pointer(event) {
            e.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        this.send_key(e, true);
    }

    fn on_key_up(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_up(this, e);
        this.send_key(e, false);
    }

    fn on_text_input(this: &Self, e: &TextInputEventArgs) {
        Self::parent_on_text_input(this, e);
        let Some(producer) = this.frame_producer() else {
            return;
        };
        if let Some(text) = e.text.as_deref().filter(|text| !text.is_empty()) {
            producer.text_input(text);
            e.set_handled(true);
        }
    }

    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        if let Some(producer) = this.frame_producer() {
            producer.focus_changed(true);
        }
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_lost_focus(this, e);
        if let Some(producer) = this.frame_producer() {
            producer.focus_changed(false);
        }
    }
}

/// Carries what an engine reports to its control, if it is still there.
struct EngineEvents {
    owner: WeakRef<WebView2>,
}

impl IWebViewEngineEvents for EngineEvents {
    fn initialized(&self, result: Result<(), WebViewError>) {
        if let Some(owner) = self.owner.upgrade() {
            owner.engine_initialized(result);
        }
    }

    fn navigation_starting(&self, navigation: &WebViewNavigation) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let args = NavigationStartingEventArgs::new(
            navigation.id,
            navigation.uri.clone(),
            navigation.is_user_initiated,
            navigation.is_redirected,
        );
        owner.navigation_starting.raise(&args);
        if !args.cancel() {
            return true;
        }
        // A canceled navigation is reported as completed at once (NativeWebView's explicit
        // cancellation report), whether or not the engine reports it too.
        owner
            .canceled_navigations
            .borrow_mut()
            .insert(navigation.id);
        owner
            .navigation_completed
            .raise(&NavigationCompletedEventArgs {
                navigation_id: navigation.id,
                is_success: false,
                web_error_status: CoreWebView2WebErrorStatus::OperationCanceled,
            });
        false
    }

    fn navigation_completed(&self, id: u64, is_success: bool, status: CoreWebView2WebErrorStatus) {
        if let Some(owner) = self.owner.upgrade() {
            if owner.canceled_navigations.borrow_mut().remove(&id) {
                return;
            }
            owner
                .navigation_completed
                .raise(&NavigationCompletedEventArgs {
                    navigation_id: id,
                    is_success,
                    web_error_status: status,
                });
        }
    }

    fn source_changed(&self, uri: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner.engine_source_changed(uri);
        }
    }

    fn history_changed(&self, can_go_back: bool, can_go_forward: bool) {
        if let Some(owner) = self.owner.upgrade() {
            owner.set_history(can_go_back, can_go_forward);
        }
    }

    fn document_title_changed(&self, title: &str) {
        if let Some(core) = self
            .owner
            .upgrade()
            .and_then(|owner| owner.core.borrow().clone())
        {
            core.set_document_title(title);
        }
    }

    fn status_text_changed(&self, text: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner.set_status_bar_text(text);
        }
    }

    fn new_window_requested(&self, uri: &str, is_user_initiated: bool) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let args = NewWindowRequestedEventArgs::new(uri.to_owned(), is_user_initiated);
        owner.new_window_requested.raise(&args);
        if !args.handled() && !uri.is_empty() {
            // Unhandled: the address is shown in this web view, so the page never opens a
            // window of the system that the application does not know of.
            owner.navigate(uri);
        }
        true
    }

    fn cursor_changed(&self, cursor: StandardCursorType) {
        if let Some(owner) = self.owner.upgrade() {
            if owner.is_frame_path_open() {
                owner.set_cursor(Some(Cursor::new(cursor)));
            }
        }
    }

    fn text_input_rect_changed(&self, rect: Option<Rect>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let client = owner
            .frame_path
            .borrow()
            .as_ref()
            .map(|path| path.text_client.clone());
        if let Some(client) = client {
            let was_editing = client.is_editing();
            client.set_rect(rect);
            // The input method asks for a client again when an editable element gets or loses
            // the focus.
            if was_editing != client.is_editing() {
                owner.raise_event(
                    &ferroui_base::input::text_input::TextInputMethodClientRequeryRequestedEventArgs::with_event(),
                );
            }
        }
    }

    fn web_message_received(&self, source: &str, json: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner
                .web_message_received
                .raise(&WebMessageReceivedEventArgs {
                    source: source.to_owned(),
                    web_message_as_json: json.to_owned(),
                });
        }
    }
}
