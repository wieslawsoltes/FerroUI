//! Tests of the back of a top level and the back gesture of the platform (#1824): a fake system
//! navigation drives the gesture (started, progressed, cancelled, completed by `BackRequested`)
//! and a `Frame` follows it.

use crate::presenters::ContentPresenter;
use crate::primitives::TemplatedControlImpl;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions, IControlTemplate};
use crate::testing::{MockWindowingPlatform, TestServices, UnitTestApplication};
use crate::{
    ContentControl, ContentControlImpl, Control, ControlImpl, Frame, FramePage, FramePageImpl, NavigationView,
    PageType, SystemNavigationManager, TopLevel, Window,
};
use ferroui_base::data::TemplateBinding;
use ferroui_base::input::raw::{
    IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType, RawPointerEventArgs, RawPointerEventType,
};
use ferroui_base::input::{
    IInputManager, InputElementImpl, InputManager, Key, KeyDeviceType, KeyboardDevice, MouseDevice, PhysicalKey,
    RawInputModifiers,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{ILayoutManager, LayoutableImpl};
use ferroui_base::numerics::Vector3;
use ferroui_base::platform::{
    BackGestureEdge, BackGestureEventArgs, BackGestureTransition, ISystemNavigationManagerImpl,
};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Ref, StyledElementImpl,
    Vector3D, Visual, VisualImpl,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

macro_rules! page_type {
    ($name:ident) => {
        #[repr(C)]
        struct $name {
            base: FramePage,
        }
        ferro_class!($name: FramePage);
        ferro_class_info!($name { new: $name::new });
        ferro_impl_classes!($name: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl,
            InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl, ContentControlImpl, FramePageImpl);
        impl $name {
            fn new() -> Ref<Self> {
                instantiate(Self { base: FramePage::construct() })
            }
        }
    };
}

page_type!(HomePage);
page_type!(DetailPage);

const HOME: PageType = PageType::of::<HomePage>();
const DETAIL: PageType = PageType::of::<DetailPage>();

type Handlers<T> = Rc<HandlerList<dyn Fn(&Rc<T>)>>;

fn subscribe<T: 'static>(handlers: &Handlers<T>, handler: Rc<dyn Fn(&Rc<T>)>) -> Rc<dyn IDisposable> {
    let token = handlers.add(handler);
    let handlers = handlers.clone();
    Disposable::create(move || {
        handlers.remove(token);
    })
}

/// A system navigation with a back gesture, driven by the tests.
#[derive(Default)]
struct FakeSystemNavigation {
    back_requested: Handlers<ferroui_base::platform::PlatformBackRequestedEvent>,
    started: Handlers<ferroui_base::platform::PlatformBackGestureEvent>,
    progressed: Handlers<ferroui_base::platform::PlatformBackGestureEvent>,
    cancelled: Handlers<ferroui_base::platform::PlatformBackGestureEvent>,
    enabled: Cell<Option<bool>>,
    transition: Cell<BackGestureTransition>,
    /// Whether the platform asks whether the application can take a back (#1825).
    needs_can_go_back: bool,
    /// What the top level reported last, and how many reports there were.
    can_go_back: Cell<Option<bool>>,
    can_go_back_reports: Cell<u32>,
}

impl FakeSystemNavigation {
    fn raise<T>(handlers: &Handlers<T>, e: T) -> Rc<T> {
        let e = Rc::new(e);
        for (_, handler) in handlers.snapshot().iter() {
            handler(&e);
        }
        e
    }

    fn start(&self, edge: BackGestureEdge) -> Rc<ferroui_base::platform::PlatformBackGestureEvent> {
        Self::raise(&self.started, ferroui_base::platform::PlatformBackGestureEvent::new(0.0, Point::new(0.0, 300.0), edge))
    }

    fn progress(&self, progress: f64, edge: BackGestureEdge) -> Rc<ferroui_base::platform::PlatformBackGestureEvent> {
        Self::raise(
            &self.progressed,
            ferroui_base::platform::PlatformBackGestureEvent::new(progress, Point::new(progress * 800.0, 300.0), edge),
        )
    }

    fn cancel(&self) -> Rc<ferroui_base::platform::PlatformBackGestureEvent> {
        Self::raise(
            &self.cancelled,
            ferroui_base::platform::PlatformBackGestureEvent::new(0.0, Point::new(0.0, 300.0), BackGestureEdge::Left),
        )
    }

    fn back(&self) -> Rc<ferroui_base::platform::PlatformBackRequestedEvent> {
        Self::raise(&self.back_requested, ferroui_base::platform::PlatformBackRequestedEvent::new())
    }
}

impl ISystemNavigationManagerImpl for FakeSystemNavigation {
    fn back_requested(
        &self,
        handler: Rc<dyn Fn(&Rc<ferroui_base::platform::PlatformBackRequestedEvent>)>,
    ) -> Rc<dyn IDisposable> {
        subscribe(&self.back_requested, handler)
    }
    fn back_gesture_started(&self, handler: ferroui_base::platform::PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.started, handler)
    }
    fn back_gesture_progressed(&self, handler: ferroui_base::platform::PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.progressed, handler)
    }
    fn back_gesture_cancelled(&self, handler: ferroui_base::platform::PlatformBackGestureHandler) -> Rc<dyn IDisposable> {
        subscribe(&self.cancelled, handler)
    }
    fn set_is_back_gesture_enabled(&self, enabled: bool) {
        self.enabled.set(Some(enabled));
    }
    fn back_gesture_transition(&self) -> BackGestureTransition {
        self.transition.get()
    }
    fn needs_can_go_back(&self) -> bool {
        self.needs_can_go_back
    }
    fn set_can_go_back(&self, can_go_back: bool) {
        self.can_go_back.set(Some(can_go_back));
        self.can_go_back_reports.set(self.can_go_back_reports.get() + 1);
    }
}

fn frame_template() -> Option<Rc<dyn IControlTemplate>> {
    Some(FuncControlTemplate::for_type::<Frame>(|_, scope| {
        let presenter = ContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".to_string()));
        for property in [
            ContentControl::content_property().as_property(),
            ContentControl::content_template_property().as_property(),
        ] {
            presenter.bind_binding(property, &TemplateBinding::new(property));
        }
        presenter.register_in_name_scope(&**scope).upcast()
    }))
}

struct Fixture {
    input_manager: Rc<dyn IInputManager>,
    navigation: Rc<FakeSystemNavigation>,
    window: Ref<Window>,
    frame: Ref<Frame>,
}

impl Fixture {
    /// The services of a test with `input_manager`, which the window uses for its back keys.
    fn services(input_manager: &Rc<dyn IInputManager>) -> TestServices {
        // Back navigation in use from the start, as on a phone (`AppBuilder::with_back_navigation`).
        crate::back_navigation::enable();
        TestServices::styled_window().with_input_manager(input_manager.clone())
    }

    /// A window with a frame that shows the detail page over the home page.
    fn with_input_manager(input_manager: Rc<dyn IInputManager>) -> Self {
        Self::with_navigation(input_manager, Rc::new(FakeSystemNavigation::default()))
    }

    /// The window and frame of [`with_input_manager`](Self::with_input_manager) on `navigation`.
    fn with_navigation(input_manager: Rc<dyn IInputManager>, navigation: Rc<FakeSystemNavigation>) -> Self {
        let window_impl = MockWindowingPlatform::create_window_mock();
        window_impl.setup_feature::<dyn ISystemNavigationManagerImpl>(navigation.clone());
        let window = Window::with_impl(window_impl);
        let frame = Frame::new();
        frame.set_template(frame_template());
        window.set_content(Some(Control::boxed(frame.clone())));
        window.show();
        frame.navigate(HOME, None).unwrap();
        frame.navigate(DETAIL, None).unwrap();
        let fixture = Self { input_manager, navigation, window, frame };
        fixture.layout();
        fixture
    }

    /// Sends a raw input event to the window; returns whether it was handled.
    fn input(&self, args: Rc<dyn IRawInputEventArgs>) -> bool {
        self.input_manager.process_input(args.clone());
        args.handled()
    }

    fn alt_left(&self) -> bool {
        self.input(Rc::new(RawKeyEventArgs::new(
            KeyboardDevice::new(),
            0,
            self.window.input_root(),
            RawKeyEventType::KeyDown,
            Key::Left,
            RawInputModifiers::ALT,
            PhysicalKey::None,
            None,
            KeyDeviceType::Keyboard,
        )))
    }

    fn mouse_back(&self) -> bool {
        self.input(Rc::new(RawPointerEventArgs::new(
            MouseDevice::new(),
            0,
            self.window.input_root(),
            RawPointerEventType::XButton1Down,
            Point::new(10.0, 10.0),
            RawInputModifiers::NONE,
        )))
    }

    fn layout(&self) {
        self.window.layout_manager().execute_layout_pass();
    }

    /// The page the frame holds for the gesture, besides its content.
    fn held_page(&self) -> Option<Ref<FramePage>> {
        self.frame.visual_children().to_vec().into_iter().find_map(|child| child.cast::<FramePage>())
    }

    fn width(&self) -> f64 {
        self.frame.current_page().unwrap().bounds().width
    }
}

#[test]
fn an_unhandled_back_request_goes_back_in_the_frame() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);

    let e = fixture.navigation.back();

    assert!(e.handled());
    assert_eq!(Some(HOME), fixture.frame.current_source_page_type());
    assert!(!fixture.frame.can_go_back());
    // Nothing more to go back to: the platform gets the request back (and closes the app).
    assert!(!fixture.navigation.back().handled());
}

#[test]
fn a_back_request_the_application_handles_leaves_the_frame() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.window.back_requested(|_, e| e.set_handled(true));

    let e = fixture.navigation.back();

    assert!(e.handled());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn is_back_gesture_enabled_false_keeps_the_previous_behaviour() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    assert_eq!(Some(true), fixture.navigation.enabled.get());

    SystemNavigationManager::set_is_back_gesture_enabled(&fixture.window, false);

    assert_eq!(Some(false), fixture.navigation.enabled.get());
    assert!(!fixture.navigation.start(BackGestureEdge::Left).handled());
    assert!(!fixture.frame.is_back_gesture_active());
    assert!(!fixture.navigation.back().handled());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn a_frame_with_is_back_gesture_enabled_false_stays_out() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);

    SystemNavigationManager::set_is_back_gesture_enabled(&fixture.frame, false);

    assert!(!fixture.navigation.back().handled());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn the_gesture_raises_its_routed_events_on_the_top_level() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let seen = Rc::new(RefCell::new(Vec::new()));
    for (name, event) in [
        ("started", TopLevel::back_gesture_started_event()),
        ("progressed", TopLevel::back_gesture_progressed_event()),
        ("cancelled", TopLevel::back_gesture_cancelled_event()),
    ] {
        let seen = seen.clone();
        fixture.window.add_handler(event, move |_, e: &BackGestureEventArgs| {
            seen.borrow_mut().push((name, e.progress(), e.edge()));
        });
    }

    fixture.navigation.start(BackGestureEdge::Right);
    fixture.navigation.progress(0.25, BackGestureEdge::Right);
    fixture.navigation.cancel();

    assert_eq!(
        vec![
            ("started", 0.0, BackGestureEdge::Right),
            ("progressed", 0.25, BackGestureEdge::Right),
            ("cancelled", 0.0, BackGestureEdge::Left),
        ],
        *seen.borrow()
    );
}

#[test]
fn a_started_gesture_shows_the_previous_page_below_the_current_one() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);

    let e = fixture.navigation.start(BackGestureEdge::Left);

    assert!(e.handled());
    assert!(fixture.frame.is_back_preview_active());
    let home = fixture.held_page().expect("the previous page is in the frame");
    assert!(home.clone().cast::<HomePage>().is_some());
    // Below the template, which shows the current page.
    assert_eq!(Some(home.clone().upcast::<Visual>()), fixture.frame.visual_children().try_get(0));
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
    fixture.layout();
    assert_eq!(fixture.width(), home.bounds().width);
}

#[test]
fn a_gesture_the_application_handles_shows_nothing() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.window.back_gesture_started(|_, e| e.set_handled(true));

    fixture.navigation.start(BackGestureEdge::Left);

    assert!(!fixture.frame.is_back_gesture_active());
    assert!(fixture.held_page().is_none());
}

#[test]
fn the_slide_follows_the_progress() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let width = fixture.width();

    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(0.5, BackGestureEdge::Left);

    let detail = fixture.frame.current_page().unwrap();
    let home = fixture.held_page().unwrap();
    assert_eq!(Vector3D::new(width * 0.5, 0.0, 0.0), detail.translation());
    assert_eq!(Vector3D::new(-width * 0.3 * 0.5, 0.0, 0.0), home.translation());
    assert_eq!(Vector3::ONE, detail.scale());
}

#[test]
fn a_gesture_from_the_right_edge_slides_to_the_left() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let width = fixture.width();

    fixture.navigation.start(BackGestureEdge::Right);
    fixture.navigation.progress(1.0, BackGestureEdge::Right);

    assert_eq!(Vector3D::new(-width, 0.0, 0.0), fixture.frame.current_page().unwrap().translation());
    assert_eq!(Vector3D::default(), fixture.held_page().unwrap().translation());
}

#[test]
fn the_scale_and_slide_shrinks_the_page() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.navigation.transition.set(BackGestureTransition::ScaleAndSlide);
    let width = fixture.width();

    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(1.0, BackGestureEdge::Left);

    let detail = fixture.frame.current_page().unwrap();
    assert_eq!(Vector3::new(0.9, 0.9, 1.0), detail.scale());
    assert_eq!(Vector3D::new(width / 20.0 - 8.0, 0.0, 0.0), detail.translation());
    assert_eq!((width / 2.0) as f32, detail.center_point().x);
    assert_eq!(Vector3D::default(), fixture.held_page().unwrap().translation());
}

#[test]
fn a_cancelled_gesture_springs_back() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(0.5, BackGestureEdge::Left);

    fixture.navigation.cancel();

    assert!(!fixture.frame.is_back_preview_active());
    // The end of the animation.
    fixture.frame.finish_back_gesture();
    assert!(!fixture.frame.is_back_gesture_active());
    assert!(fixture.held_page().is_none());
    let detail = fixture.frame.current_page().unwrap();
    assert!(detail.clone().cast::<DetailPage>().is_some());
    assert_eq!(Vector3D::default(), detail.translation());
    assert!(fixture.frame.can_go_back());
    assert_eq!(1, fixture.frame.back_stack_depth());
}

#[test]
fn a_completed_gesture_goes_back_to_the_page_it_showed() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(0.8, BackGestureEdge::Left);
    let home = fixture.held_page().unwrap();
    let detail = fixture.frame.current_page().unwrap();

    let e = fixture.navigation.back();

    assert!(e.handled());
    assert_eq!(Some(HOME), fixture.frame.current_source_page_type());
    // The page shown below is the page the frame shows now.
    assert_eq!(Some(home.clone()), fixture.frame.current_page());
    assert!(!fixture.frame.can_go_back());
    assert!(fixture.frame.can_go_forward());
    // The end of the animation: the page that was shown is gone, the transforms are reset.
    fixture.frame.finish_back_gesture();
    assert!(fixture.held_page().is_none());
    assert_eq!(None, detail.visual_parent());
    assert_eq!(Vector3D::default(), home.translation());
    assert_eq!(Vector3D::default(), detail.translation());
}

#[test]
fn a_completed_gesture_the_application_handles_springs_back() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.window.back_requested(|_, e| e.set_handled(true));
    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(0.8, BackGestureEdge::Left);

    fixture.navigation.back();

    assert!(!fixture.frame.is_back_preview_active());
    fixture.frame.finish_back_gesture();
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
    assert!(fixture.held_page().is_none());
}

#[test]
fn going_back_in_a_handler_commits_the_gesture() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let frame = fixture.frame.downgrade();
    fixture.window.back_requested(move |_, e| {
        frame.upgrade().unwrap().go_back().unwrap();
        e.set_handled(true);
    });
    fixture.navigation.start(BackGestureEdge::Left);
    let home = fixture.held_page().unwrap();

    fixture.navigation.back();

    assert_eq!(Some(home), fixture.frame.current_page());
    fixture.frame.finish_back_gesture();
    assert!(fixture.held_page().is_none());
}

#[test]
fn a_cancelled_navigation_springs_back() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.frame.navigating(|e| e.set_cancel(true)).detach();
    fixture.navigation.start(BackGestureEdge::Left);

    fixture.navigation.back();

    fixture.frame.finish_back_gesture();
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
    assert!(fixture.held_page().is_none());
}

#[test]
fn another_navigation_ends_the_gesture() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.navigation.start(BackGestureEdge::Left);
    fixture.navigation.progress(0.5, BackGestureEdge::Left);
    let detail = fixture.frame.current_page().unwrap();

    fixture.frame.navigate(HOME, None).unwrap();

    assert!(!fixture.frame.is_back_gesture_active());
    assert_eq!(Vector3D::default(), detail.translation());
    assert_eq!(2, fixture.frame.back_stack_depth());
    // The gesture's completion finds nothing to commit and goes back as a plain request.
    assert!(fixture.navigation.back().handled());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn no_gesture_without_a_page_to_go_back_to() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.frame.go_back().unwrap();

    let e = fixture.navigation.start(BackGestureEdge::Left);

    assert!(!e.handled());
    assert!(!fixture.frame.is_back_gesture_active());
}

#[test]
fn a_navigation_view_with_back_enabled_takes_the_back() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let navigation = Rc::new(FakeSystemNavigation::default());
    let window_impl = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn ISystemNavigationManagerImpl>(navigation.clone());
    let window = Window::with_impl(window_impl);
    let view = NavigationView::new();
    window.set_content(Some(Control::boxed(view.clone())));
    window.show();
    let count = Rc::new(Cell::new(0));
    view.back_requested({
        let count = count.clone();
        move |_| count.set(count.get() + 1)
    })
    .detach();

    assert!(!navigation.back().handled());
    view.set_is_back_enabled(true);
    assert!(navigation.back().handled());
    assert_eq!(1, count.get());
}

#[test]
fn the_back_keys_raise_back_requested_and_leave_the_frame() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let raised = Rc::new(Cell::new(0));
    fixture.window.back_requested({
        let raised = raised.clone();
        move |_, _| raised.set(raised.get() + 1)
    });

    // As in WinUI: the application wires the back keys to `Frame.GoBack` itself.
    assert!(!fixture.alt_left());

    assert_eq!(1, raised.get());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn the_back_mouse_button_raises_back_requested_and_leaves_the_frame() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let raised = Rc::new(Cell::new(0));
    fixture.window.back_requested({
        let raised = raised.clone();
        move |_, _| raised.set(raised.get() + 1)
    });

    assert!(!fixture.mouse_back());

    assert_eq!(1, raised.get());
    assert_eq!(Some(DETAIL), fixture.frame.current_source_page_type());
}

#[test]
fn the_back_keys_do_not_end_a_running_gesture() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    fixture.navigation.start(BackGestureEdge::Left);

    fixture.alt_left();

    assert!(fixture.frame.is_back_preview_active());
    // The system back completes it.
    assert!(fixture.navigation.back().handled());
    assert_eq!(Some(HOME), fixture.frame.current_source_page_type());
}

#[test]
fn an_application_wires_the_back_keys_to_the_frame() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);
    let frame = fixture.frame.downgrade();
    fixture.window.back_requested(move |_, e| {
        let frame = frame.upgrade().unwrap();
        if frame.can_go_back() {
            frame.go_back().unwrap();
            e.set_handled(true);
        }
    });

    assert!(fixture.alt_left());

    assert_eq!(Some(HOME), fixture.frame.current_source_page_type());
}

#[test]
fn the_platform_hears_after_each_layout_whether_the_application_can_take_a_back() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let navigation = Rc::new(FakeSystemNavigation { needs_can_go_back: true, ..Default::default() });
    let fixture = Fixture::with_navigation(input_manager, navigation);

    // The frame shows the detail page over the home page.
    assert_eq!(fixture.navigation.can_go_back.get(), Some(true));

    // Back on the home page nothing takes a back: the platform shows its own back to home.
    assert!(fixture.navigation.back().handled());
    fixture.layout();
    assert_eq!(fixture.navigation.can_go_back.get(), Some(false));
    let reports = fixture.navigation.can_go_back_reports.get();

    // A layout pass without a change reports nothing new.
    fixture.window.invalidate_measure();
    fixture.layout();
    assert_eq!(fixture.navigation.can_go_back_reports.get(), reports);

    // A BackRequested handler of the top level takes every back, even with nothing to go back to.
    fixture.window.back_requested(|_, _| {});
    fixture.window.invalidate_measure();
    fixture.layout();
    assert_eq!(fixture.navigation.can_go_back.get(), Some(true));
    assert_eq!(fixture.navigation.can_go_back_reports.get(), reports + 1);
}

#[test]
fn a_platform_that_does_not_ask_hears_nothing() {
    let input_manager: Rc<dyn IInputManager> = Rc::new(InputManager::new());
    let _app = UnitTestApplication::start(Fixture::services(&input_manager));
    let fixture = Fixture::with_input_manager(input_manager);

    fixture.navigation.back();
    fixture.layout();

    assert_eq!(fixture.navigation.can_go_back.get(), None);
    assert_eq!(fixture.navigation.can_go_back_reports.get(), 0);
}
