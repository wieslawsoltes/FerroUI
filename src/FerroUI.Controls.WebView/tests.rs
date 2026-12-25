//! The control against an engine that records what it is asked.

use crate::*;
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::frames::*;
use ferroui_base::{FerroLocator, Rect, Ref, Size};
use ferroui_controls::platform::{
    INativeControlHostControlTopLevelAttachment, INativeControlHostDestroyableControlHandle,
    INativeControlHostImpl, IPlatformHandle,
};
use ferroui_controls::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
use ferroui_controls::{Control, Window};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

#[derive(Default)]
struct Handle;

impl IPlatformHandle for Handle {
    fn handle(&self) -> isize {
        1
    }
    fn handle_descriptor(&self) -> Option<&str> {
        Some("test")
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_native_control_host_destroyable_control_handle(
        &self,
    ) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        Some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for Handle {
    fn destroy(&self) {}
}

#[derive(Default)]
struct Attachment {
    attached_to: RefCell<Option<Rc<dyn INativeControlHostImpl>>>,
    /// Whether the native view was last shown (`Some(true)`) or hidden.
    shown: Rc<Cell<Option<bool>>>,
}

impl IDisposable for Attachment {
    fn dispose(&self) {
        *self.attached_to.borrow_mut() = None;
    }
}

impl INativeControlHostControlTopLevelAttachment for Attachment {
    fn attached_to(&self) -> Option<Rc<dyn INativeControlHostImpl>> {
        self.attached_to.borrow().clone()
    }
    fn set_attached_to(&self, value: Option<Rc<dyn INativeControlHostImpl>>) {
        *self.attached_to.borrow_mut() = value;
    }
    fn is_compatible_with(&self, _host: &dyn INativeControlHostImpl) -> bool {
        true
    }
    fn hide_with_size(&self, _size: Size) {
        self.shown.set(Some(false));
    }
    fn show_in_bounds(&self, _rect: Rect) {
        self.shown.set(Some(true));
    }
}

struct Host {
    this: Weak<Host>,
    shown: Rc<Cell<Option<bool>>>,
}

impl Host {
    fn attachment(&self) -> Rc<dyn INativeControlHostControlTopLevelAttachment> {
        let host: Rc<dyn INativeControlHostImpl> = self.this.upgrade().unwrap();
        Rc::new(Attachment {
            attached_to: RefCell::new(Some(host)),
            shown: self.shown.clone(),
        })
    }
}

impl INativeControlHostImpl for Host {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn create_default_child(
        &self,
        _parent: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn INativeControlHostDestroyableControlHandle> {
        Rc::new(Handle)
    }
    fn create_new_attachment_with(
        &self,
        create: Rc<dyn Fn(Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle>>,
    ) -> Rc<dyn INativeControlHostControlTopLevelAttachment> {
        create(Rc::new(Handle));
        self.attachment()
    }
    fn create_new_attachment(
        &self,
        _handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn INativeControlHostControlTopLevelAttachment> {
        self.attachment()
    }
    fn is_compatible_with(&self, _handle: &dyn IPlatformHandle) -> bool {
        true
    }
}

type Log = Rc<RefCell<Vec<String>>>;

struct FakeEngine {
    log: Log,
    events: Rc<dyn IWebViewEngineEvents>,
    scripts: RefCell<Vec<ScriptCompletion>>,
    on_navigate: RefCell<Option<Box<dyn Fn()>>>,
    producer: Option<Rc<FakeProducer>>,
}

impl IWebViewEngine for FakeEngine {
    fn native_control(&self) -> Rc<dyn IPlatformHandle> {
        Rc::new(Handle)
    }
    fn close(&self) {
        self.log.borrow_mut().push("close".into());
    }
    fn navigate(&self, uri: &str) {
        self.log.borrow_mut().push(format!("navigate {uri}"));
        if let Some(hook) = self.on_navigate.borrow().as_ref() {
            hook();
        }
    }
    fn navigate_to_string(&self, html: &str) {
        self.log.borrow_mut().push(format!("html {html}"));
    }
    fn reload(&self) {
        self.log.borrow_mut().push("reload".into());
    }
    fn stop(&self) {
        self.log.borrow_mut().push("stop".into());
    }
    fn go_back(&self) {
        self.log.borrow_mut().push("back".into());
    }
    fn go_forward(&self) {
        self.log.borrow_mut().push("forward".into());
    }
    fn execute_script(&self, script: &str, completion: ScriptCompletion) {
        self.log.borrow_mut().push(format!("script {script}"));
        self.scripts.borrow_mut().push(completion);
    }
    fn post_web_message_as_json(&self, json: &str) {
        self.log.borrow_mut().push(format!("post {json}"));
    }
    fn capabilities(&self) -> WebViewCapabilities {
        if self.producer.is_some() {
            frame_capabilities()
        } else {
            WebViewCapabilities::default()
        }
    }
    fn frame_producer(&self) -> Option<Rc<dyn IWebViewFrameProducer>> {
        self.producer
            .clone()
            .map(|producer| producer as Rc<dyn IWebViewFrameProducer>)
    }
}

fn frame_capabilities() -> WebViewCapabilities {
    WebViewCapabilities {
        airspace_modes: vec![
            WebViewAirspaceMode::Embedded,
            WebViewAirspaceMode::GpuSurface,
            WebViewAirspaceMode::Offscreen,
        ],
        ..WebViewCapabilities::default()
    }
}

/// A frame producer with no platform engine: it publishes frames of the size it is given into
/// its mailbox, from its own budget, and records what the control asks of it.
struct FakeProducer {
    log: Log,
    mailbox: std::sync::Arc<FrameMailbox>,
    budget: FrameBudget,
    sequence: Cell<u64>,
    viewport: Cell<Option<WebViewViewport>>,
}

impl FakeProducer {
    fn new(log: Log, limits: FrameBudgetLimits) -> Self {
        Self {
            log,
            mailbox: std::sync::Arc::new(FrameMailbox::new(7, 1)),
            budget: FrameBudget::new(limits),
            sequence: Cell::new(0),
            viewport: Cell::new(None),
        }
    }

    /// Renders the page at the size it was last given and publishes the frame; `false` when the
    /// budget has no room for it.
    fn render(&self) -> bool {
        let size = self.viewport.get().expect("resized before rendering").size;
        let sequence = self.sequence.get() + 1;
        let (width, height) = (size.width as u32, size.height as u32);
        let metadata = FrameMetadata {
            identity: FrameIdentity { source: 7, generation: 1, sequence },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: std::time::Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![FramePlane { offset: 0, stride: u64::from(width * 4), length: u64::from(width * height * 4) }],
            retained_bytes: u64::from(width * height * 4),
        };
        let Ok(frame) = self.budget.lease(metadata, ()) else {
            return false;
        };
        self.sequence.set(sequence);
        self.mailbox.publish(frame).is_ok()
    }
}

struct NoImport;

impl ferroui_media_controls::TextureFrameImporter for NoImport {
    fn import(
        &self,
        _interop: &dyn ferroui_base::rendering::composition::ICompositionGpuInterop,
        _frame: &FrameLease,
    ) -> Result<ferroui_media_controls::ImportedTextureFrame, ferroui_media::MediaError> {
        Err(ferroui_media::MediaError::new(
            ferroui_media::MediaErrorKind::Unsupported,
            "the test renders no frames",
        ))
    }
}

impl IWebViewFrameProducer for FakeProducer {
    fn frames(&self) -> std::sync::Arc<FrameMailbox> {
        self.mailbox.clone()
    }
    fn importer(&self) -> Rc<dyn ferroui_media_controls::TextureFrameImporter> {
        Rc::new(NoImport)
    }
    fn resize(&self, viewport: WebViewViewport) {
        self.viewport.set(Some(viewport));
        self.log.borrow_mut().push(format!(
            "resize {}x{} @{}",
            viewport.size.width, viewport.size.height, viewport.scale
        ));
    }
    fn set_active(&self, active: bool) {
        self.log.borrow_mut().push(format!("active {active}"));
        if !active {
            self.mailbox.clear();
        }
    }
    fn pointer_input(&self, event: &WebViewPointerEvent) -> bool {
        self.log.borrow_mut().push(format!(
            "pointer {:?} {},{}",
            event.kind, event.position.x, event.position.y
        ));
        true
    }
    fn key_input(&self, event: &WebViewKeyEvent) -> bool {
        self.log
            .borrow_mut()
            .push(format!("key {:?} {}", event.key, event.is_down));
        true
    }
    fn text_input(&self, text: &str) {
        self.log.borrow_mut().push(format!("text {text}"));
    }
    fn set_composition(&self, text: Option<&str>, cursor: Option<i32>) {
        self.log
            .borrow_mut()
            .push(format!("composition {text:?} {cursor:?}"));
    }
    fn focus_changed(&self, focused: bool) {
        self.log.borrow_mut().push(format!("focus {focused}"));
    }
}

#[derive(Default)]
struct Factory {
    log: Log,
    engines: RefCell<Vec<Rc<FakeEngine>>>,
    failure: RefCell<Option<WebViewError>>,
    /// The budget of the frame producers of the engines; `None` makes engines without one.
    frames: RefCell<Option<FrameBudgetLimits>>,
}

impl IWebViewEngineFactory for Factory {
    fn capabilities(&self) -> WebViewCapabilities {
        if self.frames.borrow().is_some() {
            frame_capabilities()
        } else {
            WebViewCapabilities::default()
        }
    }

    fn create(
        &self,
        _parent: Rc<dyn IPlatformHandle>,
        events: Rc<dyn IWebViewEngineEvents>,
    ) -> Result<Rc<dyn IWebViewEngine>, WebViewError> {
        if let Some(error) = self.failure.borrow().clone() {
            return Err(error);
        }
        let producer = self
            .frames
            .borrow()
            .map(|limits| Rc::new(FakeProducer::new(self.log.clone(), limits)));
        let engine = Rc::new(FakeEngine {
            log: self.log.clone(),
            events,
            scripts: RefCell::default(),
            on_navigate: RefCell::default(),
            producer,
        });
        self.engines.borrow_mut().push(engine.clone());
        Ok(engine)
    }
}

impl Factory {
    fn engine(&self) -> Rc<FakeEngine> {
        self.engines.borrow().last().unwrap().clone()
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

struct Scene {
    _scope: Rc<dyn IDisposable>,
    _app: Box<dyn Any>,
    factory: Rc<Factory>,
    window: Ref<Window>,
    /// Whether the native view of the control was last shown or hidden.
    shown: Rc<Cell<Option<bool>>>,
}

fn scene() -> Scene {
    // A keyboard device, so that the frame path can take the focus.
    let services = TestServices::styled_window().with_keyboard_device(|| {
        Some(ferroui_base::input::KeyboardDevice::new() as Rc<dyn ferroui_base::input::IKeyboardDevice>)
    });
    let app = UnitTestApplication::start(services);
    let scope = FerroLocator::enter_scope();
    let factory = Rc::new(Factory::default());
    FerroLocator::current_mutable()
        .bind::<dyn IWebViewEngineFactory>()
        .to_constant(factory.clone() as Rc<dyn IWebViewEngineFactory>);
    let window_impl = MockWindowingPlatform::create_window_mock();
    let shown = Rc::new(Cell::new(None));
    let host: Rc<Host> = Rc::new_cyclic(|this| Host {
        this: this.clone(),
        shown: shown.clone(),
    });
    window_impl.setup_feature::<dyn INativeControlHostImpl>(host);
    let window = Window::with_impl(window_impl);
    window.set_width(200.0);
    window.set_height(100.0);
    window.show();
    Scene {
        _scope: scope,
        _app: Box::new(app),
        factory,
        window,
        shown,
    }
}

fn attach(scene: &Scene, view: &Ref<WebView2>) {
    scene.window.set_content(Some(Control::boxed(view.clone())));
    scene.window.update_layout();
    ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
}

fn detach(scene: &Scene) {
    scene.window.set_content(None);
    scene.window.update_layout();
    ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
}

#[test]
fn a_source_set_before_the_engine_is_shown_once_it_is_ready() {
    let scene = scene();
    let view = WebView2::new();
    view.set_source(Some("https://example.test/first".into()));
    view.set_source(Some("https://example.test/second".into()));
    attach(&scene, &view);
    assert!(
        scene.factory.take_log().is_empty(),
        "nothing is asked before the engine is ready"
    );
    assert!(view.core_web_view2().is_none());

    scene.factory.engine().events.initialized(Ok(()));
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/second"]
    );
    assert!(view.core_web_view2().is_some());
}

#[test]
fn commands_wait_for_the_engine_in_order_and_the_last_document_wins() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    view.navigate_to_string("<p>old</p>");
    view.post_web_message_as_string("say \"hi\"");
    view.reload();
    view.navigate_to_string("<p>new</p>");
    let script = view.execute_script_async("1 + 1");
    scene.factory.engine().events.initialized(Ok(()));
    assert_eq!(
        scene.factory.take_log(),
        [
            "post \"say \\\"hi\\\"\"",
            "reload",
            "html <p>new</p>",
            "script 1 + 1"
        ]
    );
    let completion = scene.factory.engine().scripts.borrow_mut().remove(0);
    completion(Ok("2".into()));
    assert_eq!(script.outcome().unwrap().unwrap(), Ok("2".to_owned()));
}

#[test]
fn ensure_answers_when_the_engine_is_ready_and_after() {
    let scene = scene();
    let view = WebView2::new();
    let raised = Rc::new(Cell::new(0));
    let count = raised.clone();
    view.core_web_view2_initialized().add(Rc::new(
        move |args: &CoreWebView2InitializedEventArgs| {
            assert_eq!(args.exception, None);
            count.set(count.get() + 1);
        },
    ));
    let task = view.ensure_core_web_view2_async();
    attach(&scene, &view);
    assert!(!task.is_finished());
    scene.factory.engine().events.initialized(Ok(()));
    let core = task.outcome().unwrap().unwrap().unwrap();
    assert_eq!(raised.get(), 1);
    let again = view
        .ensure_core_web_view2_async()
        .outcome()
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(Rc::ptr_eq(&core, &again));
}

#[test]
fn an_engine_that_cannot_start_answers_everything_that_waits() {
    let scene = scene();
    let error = WebViewError::Unavailable("no runtime".into());
    *scene.factory.failure.borrow_mut() = Some(error.clone());
    let view = WebView2::new();
    let ensure = view.ensure_core_web_view2_async();
    let script = view.execute_script_async("1");
    attach(&scene, &view);
    assert_eq!(ensure.outcome().unwrap().unwrap().err(), Some(error));
    assert_eq!(
        script.outcome().unwrap().unwrap(),
        Err(WebViewError::Closed)
    );
    assert!(
        view.native_control_handle().is_some(),
        "the control keeps a native child"
    );
}

#[test]
fn an_engine_that_fails_later_answers_too() {
    let scene = scene();
    let view = WebView2::new();
    let ensure = view.ensure_core_web_view2_async();
    attach(&scene, &view);
    let error = WebViewError::Engine("the runtime failed".into());
    scene
        .factory
        .engine()
        .events
        .initialized(Err(error.clone()));
    assert_eq!(ensure.outcome().unwrap().unwrap().err(), Some(error));
    assert!(view.core_web_view2().is_none());
}

#[test]
fn after_a_failed_start_nothing_waits_and_the_next_attachment_tries_again() {
    let scene = scene();
    let error = WebViewError::Unavailable("no runtime".into());
    *scene.factory.failure.borrow_mut() = Some(error.clone());
    let view = WebView2::new();
    view.set_source(Some("https://example.test/page".into()));
    attach(&scene, &view);
    assert_eq!(
        view.ensure_core_web_view2_async()
            .outcome()
            .unwrap()
            .unwrap()
            .err(),
        Some(error.clone())
    );
    assert_eq!(
        view.execute_script_async("1").outcome().unwrap().unwrap(),
        Err(error)
    );

    detach(&scene);
    *scene.factory.failure.borrow_mut() = None;
    let ensure = view.ensure_core_web_view2_async();
    attach(&scene, &view);
    scene.factory.engine().events.initialized(Ok(()));
    assert!(ensure.outcome().unwrap().unwrap().is_ok());
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/page"]
    );
}

#[test]
fn an_engine_can_call_back_into_the_control_while_commands_replay() {
    let scene = scene();
    let view = WebView2::new();
    view.set_source(Some("https://example.test/page".into()));
    view.stop();
    attach(&scene, &view);
    let weak = view.downgrade();
    *scene.factory.engine().on_navigate.borrow_mut() = Some(Box::new(move || {
        if let Some(view) = weak.upgrade() {
            view.reload();
        }
    }));
    scene.factory.engine().events.initialized(Ok(()));
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/page", "reload", "stop"]
    );
}

#[test]
fn a_handler_can_cancel_a_navigation() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    view.navigation_starting()
        .add(Rc::new(|args: &NavigationStartingEventArgs| {
            args.set_cancel(args.uri.contains("blocked"));
        }));
    let navigation = |uri: &str| WebViewNavigation {
        id: 7,
        uri: uri.into(),
        is_user_initiated: true,
        is_redirected: false,
    };
    assert!(events.navigation_starting(&navigation("https://example.test/ok")));
    assert!(!events.navigation_starting(&navigation("https://example.test/blocked")));
}

#[test]
fn the_engine_reports_the_address_without_a_new_navigation() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    scene.factory.take_log();
    events.source_changed("https://example.test/link");
    assert_eq!(view.source().as_deref(), Some("https://example.test/link"));
    assert_eq!(
        view.core_web_view2().unwrap().source(),
        "https://example.test/link"
    );
    assert!(scene.factory.take_log().is_empty());

    view.set_source(Some("https://example.test/typed".into()));
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/typed"]
    );
}

#[test]
fn the_history_and_the_title_follow_the_engine() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    events.history_changed(true, false);
    assert!(view.can_go_back());
    assert!(!view.can_go_forward());
    events.document_title_changed("A page");
    assert_eq!(view.core_web_view2().unwrap().document_title(), "A page");
    view.go_back();
    view.go_forward();
    view.stop();
    assert_eq!(scene.factory.take_log(), ["back", "forward", "stop"]);
}

#[test]
fn messages_of_the_page_arrive_as_json_and_as_strings() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    let received = Rc::new(RefCell::new(Vec::new()));
    let store = received.clone();
    view.web_message_received()
        .add(Rc::new(move |args: &WebMessageReceivedEventArgs| {
            store.borrow_mut().push((
                args.web_message_as_json.clone(),
                args.try_get_web_message_as_string(),
            ));
        }));
    events.web_message_received("https://example.test/", "\"a\\n\\u00e9\\ud83d\\ude00\"");
    events.web_message_received("https://example.test/", "{\"a\":1}");
    let received = received.borrow();
    assert_eq!(received[0].1.as_deref(), Some("a\n\u{e9}\u{1F600}"));
    assert_eq!(received[1].1, None);
}

#[test]
fn detaching_closes_the_engine_and_a_new_engine_shows_the_document_again() {
    let scene = scene();
    let view = WebView2::new();
    view.set_source(Some("https://example.test/page".into()));
    attach(&scene, &view);
    let first = scene.factory.engine();
    first.events.initialized(Ok(()));
    first.events.history_changed(true, true);
    let core = view.core_web_view2().unwrap();
    let script = view.execute_script_async("slow()");
    scene.factory.take_log();

    detach(&scene);
    assert_eq!(scene.factory.take_log(), ["close"]);
    assert_eq!(
        script.outcome().unwrap().unwrap(),
        Err(WebViewError::Closed)
    );
    assert!(view.core_web_view2().is_none());
    assert!(!view.can_go_back());
    core.navigate("https://example.test/late");
    assert_eq!(
        core.execute_script_async("late()")
            .outcome()
            .unwrap()
            .unwrap(),
        Err(WebViewError::Closed)
    );
    assert!(
        scene.factory.take_log().is_empty(),
        "a closed engine is asked nothing"
    );

    attach(&scene, &view);
    scene.factory.engine().events.initialized(Ok(()));
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/page"]
    );
    assert!(!Rc::ptr_eq(&core, &view.core_web_view2().unwrap()));
}

#[test]
fn an_engine_of_a_released_control_is_ignored() {
    let scene = scene();
    let events = {
        let view = WebView2::new();
        attach(&scene, &view);
        let events = scene.factory.engine().events.clone();
        detach(&scene);
        events
    };
    events.initialized(Ok(()));
    events.source_changed("https://example.test/");
    let navigation = WebViewNavigation {
        id: 1,
        uri: "x".into(),
        is_user_initiated: false,
        is_redirected: false,
    };
    assert!(
        !events.navigation_starting(&navigation),
        "with no control the navigation is refused"
    );
}

#[test]
fn json_strings_round_trip() {
    for text in [
        "",
        "plain",
        "\"\\/\n\r\t\u{8}\u{c}",
        "\u{1}\u{1f}",
        "\u{2028}\u{2029}",
        "\u{e9}\u{1F600}",
    ] {
        assert_eq!(
            crate::json::parse_string(&crate::json::quote(text)).as_deref(),
            Some(text)
        );
    }
    for bad in ["1", "{}", "\"", "\"\\x\"", "\"\\ud83d\"", "\"a\"b\""] {
        assert_eq!(crate::json::parse_string(bad), None, "{bad}");
    }
}

#[test]
fn the_run_time_loader_resolves_the_control_without_a_prefix() {
    use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
    let _app = UnitTestApplication::start(TestServices::styled_window());
    crate::register_types();
    let root = FerroRuntimeXamlLoader::parse_as::<Ref<Control>>(
        r#"<WebView2 xmlns="https://github.com/ferroui" Source="https://example.test/page" />"#,
        None,
    )
    .expect("the document loads without a prefix");
    let view = root.cast::<WebView2>().expect("a web view");
    assert_eq!(view.source().as_deref(), Some("https://example.test/page"));
}

#[test]
fn a_canceled_navigation_is_reported_as_completed_once() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    view.navigation_starting()
        .add(Rc::new(|args: &NavigationStartingEventArgs| {
            args.set_cancel(true)
        }));
    let completed = Rc::new(RefCell::new(Vec::new()));
    let recorded = completed.clone();
    view.navigation_completed()
        .add(Rc::new(move |args: &NavigationCompletedEventArgs| {
            recorded.borrow_mut().push(*args)
        }));
    let navigation = WebViewNavigation {
        id: 9,
        uri: "https://example.test/no".into(),
        is_user_initiated: true,
        is_redirected: false,
    };
    assert!(!events.navigation_starting(&navigation));
    assert_eq!(
        *completed.borrow(),
        [NavigationCompletedEventArgs {
            navigation_id: 9,
            is_success: false,
            web_error_status: CoreWebView2WebErrorStatus::OperationCanceled
        }]
    );
    // The engine's own report of the canceled navigation is not raised again.
    events.navigation_completed(9, false, CoreWebView2WebErrorStatus::OperationCanceled);
    assert_eq!(completed.borrow().len(), 1);
    events.navigation_completed(10, true, CoreWebView2WebErrorStatus::Unknown);
    assert_eq!(completed.borrow().len(), 2);
}

#[test]
fn status_text_and_new_window_requests_follow_the_engine() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    scene.factory.take_log();
    let texts = Rc::new(RefCell::new(Vec::new()));
    let recorded = texts.clone();
    view.status_bar_text_changed()
        .add(Rc::new(move |text: &String| {
            recorded.borrow_mut().push(text.clone())
        }));
    events.status_text_changed("https://example.test/link");
    events.status_text_changed("https://example.test/link");
    assert_eq!(view.status_bar_text(), "https://example.test/link");
    assert_eq!(*texts.borrow(), ["https://example.test/link"]);
    // An unhandled request shows the address in the web view; a handled one does not.
    assert!(events.new_window_requested("https://example.test/popup", true));
    assert_eq!(
        scene.factory.take_log(),
        ["navigate https://example.test/popup"]
    );
    view.new_window_requested()
        .add(Rc::new(|args: &NewWindowRequestedEventArgs| {
            args.set_handled(true)
        }));
    assert!(events.new_window_requested("https://example.test/other", true));
    assert!(scene.factory.take_log().is_empty());
    // Detaching clears the status text.
    detach(&scene);
    assert_eq!(view.status_bar_text(), "");
}

#[test]
fn options_and_airspace_modes_reach_the_factory_and_fall_back_to_embedded() {
    let scene = scene();
    let view = WebView2::new();
    view.set_airspace_mode(WebViewAirspaceMode::Offscreen);
    view.set_environment_options(CoreWebView2EnvironmentOptions {
        proxy: Some(WebViewProxy {
            server: "http://proxy.test:8080".into(),
            bypass_list: vec!["localhost".into()],
        }),
        ..Default::default()
    });
    attach(&scene, &view);
    // The fake factory supports only the embedded mode.
    assert_eq!(
        view.effective_airspace_mode(),
        WebViewAirspaceMode::Embedded
    );
    assert_eq!(view.capabilities(), WebViewCapabilities::default());
    assert_eq!(
        view.environment_options().proxy.unwrap().server,
        "http://proxy.test:8080"
    );
    // An engine without snapshots answers with an error, and so does one that is not ready.
    let preview = view.capture_preview_async();
    assert!(matches!(
        preview.outcome().unwrap().unwrap(),
        Err(WebViewError::Unavailable(_))
    ));
    scene.factory.engine().events.initialized(Ok(()));
    let preview = view.capture_preview_async();
    assert!(matches!(
        preview.outcome().unwrap().unwrap(),
        Err(WebViewError::Unavailable(_))
    ));
}

#[test]
fn the_authentication_broker_ends_at_the_callback_without_loading_it() {
    let scene = scene();
    let view = WebView2::new();
    attach(&scene, &view);
    let events = scene.factory.engine().events.clone();
    events.initialized(Ok(()));
    let closed = Rc::new(Cell::new(0));
    let counter = closed.clone();
    let task = WebAuthenticationBroker::authenticate_with(
        &view,
        "https://app.example/done",
        Box::new(move || counter.set(counter.get() + 1)),
    );
    let navigation = |id: u64, uri: &str| WebViewNavigation {
        id,
        uri: uri.into(),
        is_user_initiated: false,
        is_redirected: true,
    };
    assert!(events.navigation_starting(&navigation(1, "https://provider.example/login")));
    assert!(task.outcome().is_none());
    assert!(!events.navigation_starting(&navigation(2, "https://app.example/done?code=abc")));
    let result = task.outcome().unwrap().unwrap();
    assert_eq!(result.response_status, WebAuthenticationStatus::Success);
    assert_eq!(result.response_data, "https://app.example/done?code=abc");
    assert_eq!(closed.get(), 1);
    // The handlers of the flow are gone: a later callback is an ordinary navigation.
    assert!(events.navigation_starting(&navigation(3, "https://app.example/done?code=again")));

    // A failed navigation ends a flow with an error, and a cancel ends one as the user's.
    let failed = WebAuthenticationBroker::authenticate_with(
        &view,
        "https://app.example/done",
        Box::new(|| {}),
    );
    events.navigation_completed(4, false, CoreWebView2WebErrorStatus::ServerUnreachable);
    assert_eq!(
        failed.outcome().unwrap().unwrap().response_status,
        WebAuthenticationStatus::ErrorHttp
    );
    let canceled = WebAuthenticationBroker::authenticate_with(
        &view,
        "https://app.example/done",
        Box::new(|| {}),
    );
    WebAuthenticationBroker::cancel(&view);
    assert_eq!(
        canceled.outcome().unwrap().unwrap().response_status,
        WebAuthenticationStatus::UserCancel
    );
}

/// The airspace modes the engine of this platform reports before one is made (docs/webview.md,
/// #1756): Windows captures the page into FerroUI's scene (`GpuSurface`, `Offscreen`, #1752);
/// every other platform shows the engine's native view (`Embedded`) until it has a GPU frame path
/// (#1750).
#[test]
fn the_engine_of_the_platform_reports_its_airspace_modes() {
    let Some(factory) = crate::engines::default_factory() else {
        return;
    };
    let modes = factory.capabilities().airspace_modes;
    if cfg!(windows) {
        assert_eq!(
            modes,
            vec![WebViewAirspaceMode::Embedded, WebViewAirspaceMode::GpuSurface, WebViewAirspaceMode::Offscreen]
        );
    } else if cfg!(all(target_os = "linux", feature = "wpe")) {
        assert!(
            modes == vec![WebViewAirspaceMode::Embedded]
                || modes
                    == vec![
                        WebViewAirspaceMode::Embedded,
                        WebViewAirspaceMode::GpuSurface,
                        WebViewAirspaceMode::Offscreen,
                    ],
            "unexpected Linux+wpe airspace modes: {modes:?}"
        );
    } else {
        assert_eq!(modes, vec![WebViewAirspaceMode::Embedded]);
    }
}


/// A view in a frame mode whose engine has a frame producer (#1751).
fn frame_view(scene: &Scene, mode: WebViewAirspaceMode) -> (Ref<WebView2>, Rc<FakeProducer>) {
    *scene.factory.frames.borrow_mut() = Some(FrameBudgetLimits::default());
    let view = WebView2::new();
    view.set_airspace_mode(mode);
    attach(scene, &view);
    let producer = scene.factory.engine().producer.clone().unwrap();
    (view, producer)
}

#[test]
fn a_frame_mode_with_a_producer_shows_the_page_in_the_scene_and_hides_the_native_view() {
    let scene = scene();
    let (view, producer) = frame_view(&scene, WebViewAirspaceMode::Offscreen);
    assert_eq!(view.effective_airspace_mode(), WebViewAirspaceMode::Offscreen);
    assert!(view.is_frame_path_open());
    // The native view stays attached for the accessibility of the platform, and hidden.
    assert_eq!(scene.shown.get(), Some(false));
    // The page is rendered at the size of the control in device pixels, and only while shown.
    assert_eq!(scene.factory.take_log(), ["resize 200x100 @1", "active true"]);
    assert!(producer.render());
    assert_eq!(producer.budget.usage().frames, 1);

    // Embedded on the same engine: the native view is shown and no frame is asked for.
    let embedded = WebView2::new();
    attach(&scene, &embedded);
    assert_eq!(embedded.effective_airspace_mode(), WebViewAirspaceMode::Embedded);
    assert!(!embedded.is_frame_path_open());
    assert_eq!(scene.shown.get(), Some(true));
}

#[test]
fn a_frame_mode_without_a_producer_falls_back_to_embedded() {
    let scene = scene();
    let view = WebView2::new();
    view.set_airspace_mode(WebViewAirspaceMode::GpuSurface);
    attach(&scene, &view);
    assert_eq!(view.effective_airspace_mode(), WebViewAirspaceMode::Embedded);
    assert!(!view.is_frame_path_open());
    assert_eq!(scene.shown.get(), Some(true));
}

#[test]
fn a_new_size_or_scale_resizes_the_producer_once() {
    let scene = scene();
    let (_view, _producer) = frame_view(&scene, WebViewAirspaceMode::GpuSurface);
    scene.factory.take_log();
    scene.window.set_width(300.0);
    scene.window.update_layout();
    assert_eq!(scene.factory.take_log(), ["resize 300x100 @1"]);
    // An arrange at the same size asks for nothing.
    scene.window.invalidate_arrange();
    scene.window.update_layout();
    assert!(scene.factory.take_log().is_empty());
}

#[test]
fn a_hidden_or_detached_view_suspends_the_producer_and_returns_its_frames() {
    let scene = scene();
    let (view, producer) = frame_view(&scene, WebViewAirspaceMode::Offscreen);
    scene.factory.take_log();
    assert!(producer.render());
    assert_eq!(producer.budget.usage().frames, 1);

    view.set_is_visible(false);
    assert_eq!(scene.factory.take_log(), ["active false"]);
    assert_eq!(producer.budget.usage().frames, 0, "the frames go back to the budget");
    view.set_is_visible(true);
    assert_eq!(scene.factory.take_log(), ["active true"]);

    assert!(producer.render());
    detach(&scene);
    let log = scene.factory.take_log();
    assert_eq!(log.first().map(String::as_str), Some("active false"));
    assert!(log.contains(&"close".to_owned()), "{log:?}");
    assert_eq!(producer.budget.usage().frames, 0);
    assert!(!view.is_frame_path_open());
}

#[test]
fn a_full_budget_drops_a_frame_and_keeps_the_last_one() {
    let scene = scene();
    *scene.factory.frames.borrow_mut() = Some(FrameBudgetLimits {
        frames: 1,
        ..FrameBudgetLimits::default()
    });
    let view = WebView2::new();
    view.set_airspace_mode(WebViewAirspaceMode::Offscreen);
    attach(&scene, &view);
    let producer = scene.factory.engine().producer.clone().unwrap();
    assert!(producer.render());
    let first = producer.mailbox.latest().unwrap().metadata().identity.sequence;
    // The frame shown holds the only slot: the next one is not made, and the page keeps its frame.
    assert!(!producer.render());
    assert_eq!(producer.mailbox.latest().unwrap().metadata().identity.sequence, first);
    assert!(view.is_frame_path_open());
}

#[test]
fn input_of_the_control_goes_to_the_page() {
    let scene = scene();
    let (view, _producer) = frame_view(&scene, WebViewAirspaceMode::Offscreen);
    scene.factory.take_log();
    assert!(view.focusable());
    assert!(view.focus());
    assert_eq!(scene.factory.take_log(), ["focus true"]);

    use ferroui_base::input::{InputElement, Key, KeyEventArgs, TextInputEventArgs};
    let mut key = KeyEventArgs::new();
    key.key = Key::A;
    key.set_routed_event(Some(InputElement::key_down_event()));
    view.raise_event(&key);
    assert!(key.handled());
    let mut text = TextInputEventArgs::new();
    text.text = Some("a".into());
    text.set_routed_event(Some(InputElement::text_input_event()));
    view.raise_event(&text);
    assert_eq!(scene.factory.take_log(), ["key A true", "text a"]);
}

#[test]
fn the_input_method_composes_into_the_page_while_an_editable_element_has_the_focus() {
    use ferroui_base::input::text_input::TextInputMethodClientRequestedEventArgs;
    let scene = scene();
    let (view, _producer) = frame_view(&scene, WebViewAirspaceMode::Offscreen);
    scene.factory.take_log();
    let request = || {
        let args = TextInputMethodClientRequestedEventArgs::new();
        args.set_routed_event(Some(
            ferroui_base::input::InputElement::text_input_method_client_requested_event(),
        ));
        view.raise_event(&args);
        args.client()
    };
    assert!(request().is_none(), "no editable element has the focus");

    let events = scene.factory.engine().events.clone();
    events.text_input_rect_changed(Some(Rect::new(10.0, 20.0, 1.0, 16.0)));
    let client = request().expect("the page composes");
    assert_eq!(client.cursor_rectangle(), Rect::new(10.0, 20.0, 1.0, 16.0));
    client.set_preedit_text_with_cursor(Some("ka"), Some(2));
    assert_eq!(scene.factory.take_log(), ["composition Some(\"ka\") Some(2)"]);

    events.text_input_rect_changed(None);
    assert!(request().is_none());
}

#[test]
fn the_cursor_of_the_page_is_the_cursor_of_the_control() {
    let scene = scene();
    let (view, _producer) = frame_view(&scene, WebViewAirspaceMode::Offscreen);
    scene
        .factory
        .engine()
        .events
        .cursor_changed(ferroui_base::input::StandardCursorType::Hand);
    assert!(view.cursor().is_some());
    detach(&scene);
    assert!(view.cursor().is_none(), "the cursor goes with the frame path");
}

#[test]
fn a_frame_keeps_its_own_size_until_one_of_the_new_size_arrives() {
    use crate::frames::frame_arrange_size;
    let final_size = Size::new(300.0, 200.0);
    // No frame yet: the presenter takes the bounds (it shows nothing).
    assert_eq!(frame_arrange_size(None, 2.0, final_size), final_size);
    // A frame of the former size is shown at its own size in device pixels, not stretched.
    assert_eq!(frame_arrange_size(Some((400, 300)), 2.0, final_size), Size::new(200.0, 150.0));
    assert_eq!(frame_arrange_size(Some((600, 400)), 2.0, final_size), final_size);
}
