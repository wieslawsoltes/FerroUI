//! The operations of the local performance gate: one change, one step of input, one burst or one
//! start, each in a content of a size and of a multiple of it, in a headless window of
//! 1280 x 820 points over the compositor of the desktop. The scenes of `frames.rs` say what a frame
//! of a screen costs; an operation says what one thing costs on each of the two threads, what that
//! cost follows, and what is left of it. Run them in an optimised build, alone:
//!
//! ```sh
//! cargo test -p ferroui-frame-benchmarks --release --test operations -- --ignored --nocapture --test-threads=1
//! ```
//!
//! They are counted and not timed: the instructions a thread retires do not move with what else the
//! machine does. A frame begins when the one before it was drawn (`Place::frame`), so that the same
//! code draws the same frames in every run, and all clocks move by a sixtieth of a second a frame
//! ([`Time`]): that of the timers and of the animations, which is the one of an application
//! (`MediaContext::clock`), and that of the compositor.
//!
//! `GATE_SURFACE=none` draws into nothing, so that the count of the render thread is what the framework does there and not
//! what the rasterizer does; `raster`, the default, draws into memory.
//!
//! `GATE_SIZE=1000` measures the sizes named alone (commas between them), `GATE_TIMES=10` another
//! number of operations. Each size prints a line for the gate, and one for each of its steps where an
//! operation does something and undoes it (`a menu, open`; `a menu, close`):
//!
//! ```text
//! GATE {"bench":"operations/a text[1000]","operation":"a text","size":1000,"follows":"change","times":60,"frames":60,"rendered":60,"woken":60,"ticks":60,"ui_instructions":41200,"ui_middle":41100,"ui_most":48000,"render_instructions":310400,"render_middle":309000,"render_most":330000,"start_ui_instructions":4100000,"start_render_instructions":2600000,"held_bytes":1048576,"growth_bytes":12,"grown_bytes":720,"left_bytes":20480,"surface":"raster"}
//! ```
//!
//! `ui_instructions` and `render_instructions` are what one operation took on each thread, with all the
//! frames that follow from it (the mean of the measured ones), `..._middle` their median and `..._most` the
//! one that took the most, which shows what is done once in a while; `frames` and `rendered` are the frames
//! of all the measured operations and those that a window received; `woken` the frames in which something
//! woke the UI thread (a job, a timer, a render pass), and `ticks` how often the render thread was asked for
//! a frame, both zero for a window in which nothing happens; `start_ui_instructions` and
//! `start_render_instructions` building the content, showing it and its first frames. The memory is that of
//! the allocator, to the byte: `held_bytes`, what the shown content holds; `growth_bytes`, by how much an
//! operation makes it grow, and `grown_bytes`, by how much all the measured ones did; and `left_bytes`, what is
//! still allocated when the content has gone.
//!
//! `GATE_PROVE=1` counts nothing and holds each operation against its name (`prove`): how many elements
//! the content has, whether the operations give other pictures, and whether what they change is
//! changed; a line `PROOF {...}` for each size, whose `faults` are empty.
//!
//! `follows` says what the count of a frame follows when the content is larger: the `change`, which
//! is the same at every size, or the `size`. `scripts/perf/gate.py` holds the sizes of an operation
//! against that.

use ferroui_base::animation::{
    Animation, BrushTransition, DoubleTransition, IAnimationSetter, IGlobalClock, ITransition, IterationCount, KeyFrame, SignedDuration,
    TransformOperationsTransition, Transitions,
};
use ferroui_base::collections::FerroList;
use ferroui_base::data::core::Value;
use ferroui_base::data::model::Model;
use ferroui_base::data::{BindingBase, ReflectionBinding};
use ferroui_base::input::raw::{
    IRawInputEventArgs, RawKeyEventArgs, RawMouseWheelEventArgs, RawKeyEventType, RawPointerEventArgs, RawPointerEventType, RawTextInputEventArgs,
};
use ferroui_base::input::{
    IInputDevice, IKeyboardDevice, IKeyboardNavigationHandler, InputElement, InputManager, Key, KeyDeviceType, KeyboardDevice,
    KeyboardNavigationHandler, MouseDevice, PhysicalKey, RawInputModifiers,
};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, FontFamily, FontManager, IBrush, ITransform, ImmutableBlurEffect, MediaContext, SolidColorBrush, TextWrapping,
    TranslateTransform, VisualBrush,
};
use ferroui_base::platform::surfaces::{
    FramebufferLockProperties, IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface,
    IPlatformRenderSurfaceRenderTarget,
};
use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormats, RenderTargetSceneInfo, RetainedFramebuffer};
use ferroui_base::rendering::composition::animations::AnimationIterationBehavior;
use ferroui_base::rendering::composition::{Compositor, ElementComposition, ICompositionObjectAnimations};
use ferroui_base::styling::{Selectors, Setter, Style, ThemeVariant};
use ferroui_base::threading::{
    Dispatcher, DispatcherImplEvent, DispatcherPriority, DispatcherTimer, IDispatcherImpl, IDispatcherImplWithPendingInput,
    IDispatcherSignal,
};
use ferroui_base::{
    ferro_model, BoxedValue, FerroLocator, ObjectType, PixelSize, Point, Ref, Size, Thickness, Upcast, Vector, Vector3D, Visual,
};
use ferroui_controls::documents::{Run, TextElement};
use ferroui_controls::platform::{ITopLevelImpl, IWindowImpl};
use ferroui_controls::primitives::{Popup, ScrollBarVisibility, Thumb};
use ferroui_controls::templates::{FuncDataTemplate, FuncTemplate};
use ferroui_controls::testing::{CompositorTestServices, MockWindowImpl, MockWindowingPlatform, TestServices};
use ferroui_controls::{
    Application, AssignedBinding, Border, Button, Canvas, CheckBox, ColumnDefinitions, ComboBox, Control, Flyout, Grid, GridSplitter,
    ItemsControl, ItemsSource, ListBox, Menu, MenuItem, Panel, ProgressBar, RowDefinitions, ScrollViewer, SelectionMode, Slider, StackPanel, TabControl,
    TabItem, TableView, TableViewColumnHeader, TableViewTextColumn, TextBlock, TextBox, ToolTip, TreeView, TreeViewItem, Window, WindowResizeReason, WrapPanel,
};
use ferroui_frame_benchmarks::{page_in_the_program, Roboto};
use ferroui_themes_fluent::FluentTheme;
use counting::nothing::NothingSurface;
use harness::{allocated, thread_counts, with_backend, Counts, WokenRenderLoop};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

// Of what the scenes count alike, the operations take the surfaces alone.
#[allow(dead_code)]
mod counting;
mod harness;

const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 820.0;

/// The frames a content that was shown or taken out has until nothing of it is left to do.
const SETTLE_FRAMES: usize = 30;
/// The operations before the measured ones.
const WARM_UP: usize = 12;

// --- the surface ---------------------------------------------------------------------------------

/// A window or a popup drawn into memory, as large as its scene is.
struct Surface {
    frames: Arc<AtomicU32>,
    pictures: Pictures,
}

/// The digest of the picture each window shows, for the proofs.
type Pictures = Arc<Mutex<BTreeMap<u32, u64>>>;

impl IPlatformRenderSurface for Surface {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for Surface {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        static TARGETS: AtomicU32 = AtomicU32::new(0);
        Rc::new(Target {
            framebuffer: RefCell::new(None),
            frames: self.frames.clone(),
            pictures: self.pictures.clone(),
            number: TARGETS.fetch_add(1, Ordering::SeqCst),
        })
    }
}

struct Target {
    framebuffer: RefCell<Option<Rc<RetainedFramebuffer>>>,
    frames: Arc<AtomicU32>,
    pictures: Pictures,
    number: u32,
}

impl IPlatformRenderSurfaceRenderTarget for Target {}

impl IFramebufferRenderTarget for Target {
    fn lock(&self, scene_info: &RenderTargetSceneInfo) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
        let size = PixelSize::new(scene_info.size.width.max(1), scene_info.size.height.max(1));
        let mut framebuffer = self.framebuffer.borrow_mut();
        if let Some(old) = framebuffer.take_if(|framebuffer| framebuffer.size() != size) {
            old.dispose();
        }
        let framebuffer =
            framebuffer.get_or_insert_with(|| RetainedFramebuffer::new(size, PixelFormats::RGBA8888, AlphaFormat::Premul));
        let frames = self.frames.clone();
        let (pictures, number, is_proving) = (self.pictures.clone(), self.number, is_proving());
        let locked = framebuffer.lock(Vector::new(96.0, 96.0), move |framebuffer| {
            frames.fetch_add(1, Ordering::SeqCst);
            if is_proving {
                pictures.lock().unwrap_or_else(|e| e.into_inner()).insert(number, digest_of(framebuffer));
            }
        });
        (locked, FramebufferLockProperties::default())
    }

    fn dispose(&self) {
        self.pictures.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.number);
        if let Some(framebuffer) = self.framebuffer.borrow_mut().take() {
            framebuffer.dispose();
        }
    }
}

// --- the time and the loop -----------------------------------------------------------------------

/// The time of all clocks: it moves by a sixtieth of a second with each frame of a [`Place`], whatever the time is, so that an
/// animation has the same frames and a timer is due in the same one in every run.
#[derive(Clone, Default)]
struct Time(Arc<AtomicU32>);

impl Time {
    fn next_frame(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    fn elapsed(&self) -> Duration {
        Duration::from_nanos(u64::from(self.0.load(Ordering::SeqCst)) * 1_000_000_000 / 60)
    }
}

/// The loop of the UI thread, a frame at a time: it handles what woke it and the timers that are due, as the loop of a platform does,
/// and says whether there was anything.
struct UiLoop {
    time: Time,
    /// The time of the dispatcher when the loop took over.
    began: i64,
    thread: thread::ThreadId,
    is_woken: Arc<AtomicBool>,
    due: Cell<Option<i64>>,
    signaled: DispatcherImplEvent,
    timer: DispatcherImplEvent,
}

/// Wakes the loop, from any thread.
struct Wake(Arc<AtomicBool>);

impl IDispatcherSignal for Wake {
    fn signal(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl UiLoop {
    /// The loop of the dispatcher of this thread from now on.
    fn install(time: &Time) -> Rc<UiLoop> {
        let ui_loop = Rc::new(UiLoop {
            time: time.clone(),
            began: Dispatcher::ui_thread().platform_impl().now(),
            thread: thread::current().id(),
            is_woken: Arc::default(),
            due: Cell::new(None),
            signaled: DispatcherImplEvent::new(),
            timer: DispatcherImplEvent::new(),
        });
        Dispatcher::initialize_ui_thread_dispatcher(ui_loop.clone());
        ui_loop
    }

    /// Handles what there is until nothing is left, and says whether there was anything.
    fn run_until_idle(&self) -> bool {
        const MOST_TURNS: usize = 10_000;
        for turn in 0..MOST_TURNS {
            let is_due = self.due.get().is_some_and(|due| due <= self.now());
            let is_woken = self.is_woken.swap(false, Ordering::SeqCst);
            if is_due {
                self.timer.raise();
            }
            if is_woken {
                self.signaled.raise();
            }
            if !is_due && !is_woken {
                return turn > 0;
            }
        }
        panic!("the UI thread does not come to rest within a frame");
    }
}

impl IDispatcherImpl for UiLoop {
    fn current_thread_is_loop_thread(&self) -> bool {
        thread::current().id() == self.thread
    }

    fn signal(&self) {
        self.is_woken.store(true, Ordering::SeqCst);
    }

    fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
        Arc::new(Wake(self.is_woken.clone()))
    }

    fn signaled(&self) -> &DispatcherImplEvent {
        &self.signaled
    }

    fn timer(&self) -> &DispatcherImplEvent {
        &self.timer
    }

    fn now(&self) -> i64 {
        self.began + self.time.elapsed().as_millis() as i64
    }

    fn update_timer(&self, due_time_in_ms: Option<i64>) {
        self.due.set(due_time_in_ms);
    }

    fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
        Some(self)
    }
}

/// The input of a frame is handled before its jobs: none is waiting then, and the jobs of all priorities run in the frame.
impl IDispatcherImplWithPendingInput for UiLoop {
    fn can_query_pending_input(&self) -> bool {
        true
    }

    fn has_pending_input(&self) -> bool {
        false
    }
}

// --- the place -----------------------------------------------------------------------------------

/// A window with what it is drawn into.
struct Shown {
    window: Ref<Window>,
    window_impl: Rc<MockWindowImpl>,
}

/// Where the operations happen: an application with a window, its pointer and its keyboard.
struct Place {
    shown: Shown,
    // Declared before the services: the compositor is dropped before the application.
    compositor: Rc<Compositor>,
    render_loop: Arc<WokenRenderLoop>,
    render_thread: Option<thread::JoinHandle<()>>,
    mouse: Rc<MouseDevice>,
    time: Time,
    ui_loop: Rc<UiLoop>,
    frames: Arc<AtomicU32>,
    pictures: Pictures,
    _services: CompositorTestServices,
}

/// What a frame took on the UI thread and on the render thread.
#[derive(Clone, Copy, Default)]
struct Frame {
    ui: Counts,
    render: Counts,
    /// How many frames something woke the UI thread in.
    woken: u32,
    /// How often the render thread was asked for a frame.
    ticks: u32,
}

impl Place {
    fn open() -> Rc<Place> {
        if std::env::var_os("PERF_FONTS").is_none() {
            std::env::set_var("PERF_FONTS", concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/FerroUI.Themes.Material/Assets"));
        }
        let services = CompositorTestServices::start(
            with_backend(TestServices::styled_window())
                .with_input_manager(Rc::new(InputManager::new()))
                .with_keyboard_device(|| Some(KeyboardDevice::new() as Rc<dyn IKeyboardDevice>))
                .with_keyboard_navigation(|| Some(KeyboardNavigationHandler::new() as Rc<dyn IKeyboardNavigationHandler>))
                .with_theme(|| FluentTheme::new().as_style()),
        );
        // The loop and the clock of the animations are those of an application, whose time moves with the frames.
        let time = Time::default();
        let ui_loop = UiLoop::install(&time);
        FerroLocator::current_mutable().bind::<dyn IGlobalClock>().to_constant(MediaContext::instance().clock());
        Application::current().expect("an application").set_requested_theme_variant(Some(ThemeVariant::light()));
        FontManager::current().add_font_collection(Rc::new(Roboto::new()));

        let render_loop = Arc::new(WokenRenderLoop::default());
        let scheduler = MediaContext::instance().scheduler();
        let compositor_time = time.clone();
        let compositor = Compositor::with_render_thread(
            render_loop.clone(),
            None,
            true,
            &scheduler,
            Dispatcher::ui_thread(),
            None,
            Some(Arc::new(move || compositor_time.elapsed())),
        );
        let frames = Arc::new(AtomicU32::new(0));
        let pictures = Pictures::default();
        let shown = Shown::new(&compositor, &frames, &pictures);
        shown.window.show();
        let thread_loop = render_loop.clone();
        let render_thread = Some(thread::spawn(move || thread_loop.run()));
        let mouse = MouseDevice::new();
        let place = Place { shown, compositor, render_loop, render_thread, mouse, time, ui_loop, frames, pictures, _services: services };
        place.settle();
        Rc::new(place)
    }

    /// Another window with a content.
    fn window(&self, content: &Ref<Control>) -> Shown {
        let shown = Shown::new(&self.compositor, &self.frames, &self.pictures);
        shown.window.set_content(Some(Control::boxed(content)));
        shown.window.show();
        shown
    }

    /// A frame: `work` on the UI thread, as a handler of an event would, the timers that are due and the jobs
    /// (the animations, the layout, the recording and the commit), and then the drawing of the frame.
    fn frame(&self, work: impl FnOnce()) -> Frame {
        let (render, ticks) = (self.render_loop.tick_counts(), self.render_loop.ticks());
        self.time.next_frame();
        let ui = thread_counts();
        work();
        let is_woken = self.ui_loop.run_until_idle();
        let ui = thread_counts() - ui;
        self.render_loop.finish_frame();
        Frame { ui, render: self.render_loop.tick_counts() - render, woken: u32::from(is_woken), ticks: self.render_loop.ticks() - ticks }
    }

    /// The digest of what all windows show.
    fn pictures(&self) -> u64 {
        let mut digest = Digest::default();
        self.pictures.lock().unwrap_or_else(|e| e.into_inner()).values().for_each(|picture| digest.add(*picture));
        digest.0
    }

    /// Lets a content that was shown or taken out come to rest.
    fn settle(&self) {
        for _ in 0..SETTLE_FRAMES {
            self.frame(|| ());
        }
    }

    fn input(&self, args: Rc<dyn IRawInputEventArgs>) {
        let input = ITopLevelImpl::input(&*self.shown.window_impl).expect("the window has input");
        let window_id = ITopLevelImpl::window_id(&*self.shown.window_impl);
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*input, window_id, &args);
    }

    fn pointer(&self, type_: RawPointerEventType, position: Point) {
        self.pointer_with(type_, position, type_ == RawPointerEventType::LeftButtonDown);
    }

    fn pointer_with(&self, type_: RawPointerEventType, position: Point, is_pressed: bool) {
        let modifiers = if is_pressed { RawInputModifiers::LEFT_MOUSE_BUTTON } else { RawInputModifiers::NONE };
        let root = self.shown.window.input_root();
        self.input(Rc::new(RawPointerEventArgs::new(self.mouse.clone(), 0, root, type_, position, modifiers)));
    }

    /// The user goes to a point and clicks.
    fn click(&self, at: Point) {
        self.pointer(RawPointerEventType::Move, at);
        self.pointer(RawPointerEventType::LeftButtonDown, at);
        self.pointer(RawPointerEventType::LeftButtonUp, at);
    }

    /// The middle of a control in the window.
    fn middle_of(&self, control: &Control) -> Point {
        let size = control.bounds().size();
        control.translate_point(Point::new(size.width / 2.0, size.height / 2.0), &self.shown.window).expect("the control is shown")
    }

    fn click_on(&self, control: &Control) {
        self.click(self.middle_of(control));
    }

    /// The wheel is turned over a point.
    fn wheel(&self, at: Point, lines: f64) {
        let root = self.shown.window.input_root();
        self.input(Rc::new(RawMouseWheelEventArgs::new(self.mouse.clone(), 0, root, at, Vector::new(0.0, lines), RawInputModifiers::NONE)));
    }

    fn keyboard() -> Rc<dyn IInputDevice> {
        KeyboardDevice::instance().expect("a keyboard")
    }

    fn key(&self, key: Key) {
        for type_ in [RawKeyEventType::KeyDown, RawKeyEventType::KeyUp] {
            self.input(Rc::new(RawKeyEventArgs::new(
                Self::keyboard(),
                0,
                self.shown.window.input_root(),
                type_,
                key,
                RawInputModifiers::NONE,
                PhysicalKey::None,
                None,
                KeyDeviceType::Keyboard,
            )));
        }
    }

    fn type_text(&self, text: &str) {
        self.input(Rc::new(RawTextInputEventArgs::new(Self::keyboard(), 0, self.shown.window.input_root(), text)));
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.render_loop.stop();
        if let Some(handle) = self.render_thread.take() {
            let _ = handle.join();
        }
        self.shown.window.close();
    }
}

/// What a window or a popup is drawn into: memory, or nothing.
fn surface(frames: &Arc<AtomicU32>, pictures: &Pictures) -> Vec<Arc<dyn IPlatformRenderSurface>> {
    match counting::surface() {
        "raster" => vec![Arc::new(Surface { frames: frames.clone(), pictures: pictures.clone() })],
        "none" => {
            assert!(!is_proving(), "a proof needs the pictures of a framebuffer: GATE_PROVE has no GATE_SURFACE=none");
            vec![Arc::new(NothingSurface::new(frames.clone()))]
        }
        other => panic!("GATE_SURFACE={other}: the operations are drawn into a framebuffer (raster) or into nothing (none)"),
    }
}

impl Shown {
    fn new(compositor: &Rc<Compositor>, frames: &Arc<AtomicU32>, pictures: &Pictures) -> Shown {
        let window_impl = MockWindowingPlatform::create_window_mock_with_size(WIDTH, HEIGHT);
        window_impl.setup_compositor(Some(compositor.clone()));
        window_impl.setup_surfaces(surface(frames, pictures));
        // A popup is a window of its own, as on a desktop, and is drawn as the window is.
        let parent = Rc::downgrade(&window_impl);
        let popup_compositor = compositor.clone();
        let (frames, pictures) = (frames.clone(), pictures.clone());
        window_impl.setup_create_popup(move |_| {
            let popup = MockWindowingPlatform::create_popup_mock(parent.upgrade()?);
            popup.setup_compositor(Some(popup_compositor.clone()));
            popup.setup_surfaces(surface(&frames, &pictures));
            Some(popup)
        });
        let window = Window::with_impl(window_impl.clone());
        window.set_width(WIDTH);
        window.set_height(HEIGHT);
        TextElement::set_font_family_on(&window, FontFamily::new(Roboto::FAMILY));
        Shown { window, window_impl }
    }

    /// The user drags the edge of the window.
    fn resize(&self, width: f64, height: f64) {
        self.window_impl.resize(Size::new(width, height), WindowResizeReason::User);
    }
}

// --- the operations ------------------------------------------------------------------------------

/// What an operation does, with its number.
type Step = Box<dyn Fn(&Rc<Place>, usize)>;

/// What an operation changes, as text: what it says before an operation differs from what it says after it.
type Seen = Box<dyn Fn(&Rc<Place>, usize) -> String>;

/// A content and what is done to it.
struct Stage {
    content: Ref<Control>,
    step: Step,
    /// For the proof of an operation of which the picture does not say enough.
    seen: Option<Seen>,
}

impl Stage {
    fn new(content: &Ref<impl ObjectType + Upcast<Control>>, step: impl Fn(&Rc<Place>, usize) + 'static) -> Stage {
        Stage { content: content.clone().upcast(), step: Box::new(step), seen: None }
    }

    fn seen(self, seen: impl Fn(&Rc<Place>, usize) -> String + 'static) -> Stage {
        Stage { seen: Some(Box::new(seen)), ..self }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Follows {
    /// The operation costs the same in a larger content.
    Change,
    /// It is done to all of it.
    Size,
}
use Follows::{Change, Size as Whole};

struct Operation {
    name: &'static str,
    sizes: &'static [usize],
    follows: Follows,
    /// The frames an operation has, itself in the first.
    every: usize,
    /// What the operations do in turn, for those that do and undo: each is counted by itself, so that a cheaper one does not hide a dearer one.
    steps: &'static [&'static str],
    /// How often it is measured.
    times: usize,
    build: fn(&Rc<Place>, usize) -> Stage,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn measure(operation: &Operation) {
    // The harness of the tests writes the name of the test and does not end the line.
    println!();
    static WARMED: std::sync::Once = std::sync::Once::new();
    WARMED.call_once(|| {
        page_in_the_program();
        // What a process does once: the pages of its code, its fonts, the first of each kind.
        let place = Place::open();
        let form = form(4);
        place.shown.window.set_content(Some(Control::boxed(&form)));
        place.settle();
    });
    let sizes = variable("GATE_SIZE");
    for size in operation.sizes {
        if sizes.as_ref().is_none_or(|sizes| sizes.split(',').any(|named| named.trim().parse() == Ok(*size))) {
            if is_proving() { prove(operation, *size) } else { measure_size(operation, *size) }
        }
    }
}

// --- the proofs ----------------------------------------------------------------------------------

/// What the pictures say of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picture {
    /// Every operation gives another picture; one of twenty may not: a text two points high looks like another one, a neighbour is out of the window.
    Another,
    /// Every operation is drawn, and many give another picture: of the others what changes is hidden.
    Sometimes,
    /// The window is drawn anew and looks as before.
    Alike,
    /// Nothing is drawn.
    None,
}

/// What the pictures of an operation have to say, by its name.
fn picture_of(name: &str) -> Picture {
    match name {
        "nothing" | "an unused resource" | "a local value" | "a number" | "a number that may be refused" | "a direct number" | "jobs" | "a timer"
        | "a hidden progress bar" | "paused animations of the compositor" => Picture::None,
        "a content" | "a form" | "a content that comes back" => Picture::Alike,
        // Boxes that lie over one another, and styles of which a stronger one may be on.
        "a z-index" | "a pile" | "classes in combination" => Picture::Sometimes,
        // Moments in which both parts of a bar are out of its track.
        "a progress bar" => Picture::Sometimes,
        // What is seen of it are the rows that move on by one, or the bar of the list, or nothing, as the list keeps its place.
        "an item above the view" => Picture::Sometimes,
        _ => Picture::Another,
    }
}

/// Holds an operation against its name (`GATE_PROVE=1`): the elements the content has, the pictures its operations give, and what
/// [`Stage::seen`] says. The digest of all pictures is the same for two states of the framework that draw the same.
fn prove(operation: &Operation, size: usize) {
    let place = Place::open();
    let mut stage = None;
    place.frame(|| {
        let built = (operation.build)(&place, size);
        place.shown.window.set_content(Some(Control::boxed(&built.content)));
        stage = Some(built);
    });
    let stage = stage.expect("a content");
    place.settle();
    let elements = elements_below(&place.shown.window.clone().upcast());
    let operations = WARM_UP + operation.times.min(60);
    let mut digest = Digest::default();
    let (mut drew, mut changed, mut changed_frames, mut seen) = (0, 0, 0, 0);
    for time in 0..operations {
        let before = stage.seen.as_ref().map(|seen| seen(&place, time));
        let (first, drawn) = (place.pictures(), place.frames.load(Ordering::SeqCst));
        let mut picture = first;
        for frame in 0..operation.every {
            place.frame(|| {
                if frame == 0 {
                    (stage.step)(&place, time);
                }
            });
            let next = place.pictures();
            changed_frames += usize::from(next != picture && time >= WARM_UP);
            picture = next;
            digest.add(next);
        }
        if time < WARM_UP {
            continue;
        }
        drew += usize::from(place.frames.load(Ordering::SeqCst) != drawn);
        changed += usize::from(picture != first);
        seen += usize::from(stage.seen.as_ref().is_some_and(|seen| before.as_ref() != Some(&seen(&place, time))));
    }
    let of = operations - WARM_UP;
    // A frame of an animation is another picture as well.
    let animated = matches!(operation.name, "a transition" | "a transition of a fill" | "transitions that start again");
    let expected = picture_of(operation.name);
    let mut faults = Vec::new();
    let mut expect = |is: bool, what: &str| if !is { faults.push(String::from(what)) };
    match expected {
        Picture::Another => expect(changed * 20 >= of * 19, "every operation gives another picture"),
        Picture::Sometimes => expect(drew == of && changed * 4 >= of, "every operation is drawn, and many give another picture"),
        Picture::Alike => expect(drew == of && changed == 0, "the window is drawn anew and looks as before"),
        Picture::None => expect(drew == 0, "nothing is drawn"),
    }
    expect(stage.seen.is_none() || seen == of, "every operation changes what it names");
    expect(!animated || changed_frames >= of * 8, "most frames of a transition give another picture");
    expect(elements >= least_elements(operation, size), "the content has as many elements as its size says");
    println!(
        "PROOF {{\"operation\":\"{}\",\"size\":{size},\"elements\":{elements},\"operations\":{of},\"drew\":{drew},\"changed\":{changed},\
         \"changed_frames\":{changed_frames},\"seen\":{},\"digest\":\"{:016x}\",\"expected\":\"{expected:?}\",\"faults\":{faults:?}}}",
        operation.name,
        if stage.seen.is_some() { seen.to_string() } else { String::from("null") },
        digest.0,
    );
}

/// The elements a content has at least: the sizes of the trees are elements, all others are things that have one or more.
fn least_elements(operation: &Operation, size: usize) -> usize {
    match operation.name {
        // Sizes of what is no element, or is not shown at once: letters, lines, inlines, timers, jobs, rows of a list, items of a menu, other windows, what was there before.
        "a window of controls" | "a menu" | "a combo box" | "a flyout" | "a row clicked" | "a wheel over a list" | "a page of a list"
        | "a node of a tree" | "a sort of a table" | "nothing after a burst" | "a window" | "one of many windows" | "all of many windows" | "a popup" | "a scroll" | "a scroll by a page"
        | "an item first" | "an item replaced" | "an item moved" | "an item above the view" | "an item in the view" | "items replaced"
        | "a selection" | "a selection of everything" | "a jump in a list" | "a letter" | "a letter of a line"
        | "a letter of paragraphs" | "a caret" | "a part selected" | "a line more" | "a text of an inline" | "a color of an inline"
        | "classes in combination" | "jobs" | "a timer" | "a progress bar" | "a hidden progress bar" => 1,
        // Rows of 24 points for four elements each.
        "a scroll of a content" => size / 2,
        // A tile less than the size has room for.
        _ => size - size % TILE - TILE.min(size / 2),
    }
}

/// A number for a row of numbers.
struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Digest(0xCBF2_9CE4_8422_2325)
    }
}

impl Digest {
    fn add(&mut self, value: u64) {
        self.0 = (self.0 ^ value).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(29);
    }
}

/// The digest of the pixels of a picture.
fn digest_of(framebuffer: &RetainedFramebuffer) -> u64 {
    let mut digest = Digest::default();
    let size = framebuffer.size();
    digest.add(size.width as u64);
    // SAFETY: the framebuffer has `height` rows of `row_bytes` bytes, and its frame is done: nobody writes to it now.
    let bytes = unsafe { std::slice::from_raw_parts(framebuffer.address(), framebuffer.row_bytes() as usize * size.height as usize) };
    for row in bytes.chunks_exact(framebuffer.row_bytes() as usize) {
        row[..size.width as usize * 4].chunks_exact(4).for_each(|pixel| digest.add(u64::from(u32::from_ne_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]))));
    }
    digest.0
}

fn is_proving() -> bool {
    variable("GATE_PROVE").is_some()
}

fn elements_below(visual: &Ref<Visual>) -> usize {
    let children = visual.visual_children();
    1 + (0..children.count()).map(|index| elements_below(&children.get(index))).sum::<usize>()
}

/// The place of the focused element in the tree.
fn focused_place(visual: &Ref<Visual>, count: &mut usize) -> Option<usize> {
    let place = *count;
    *count += 1;
    if visual.downcast_ref::<InputElement>().is_some_and(|element| element.is_focused()) {
        return Some(place);
    }
    let children = visual.visual_children();
    (0..children.count()).find_map(|index| focused_place(&children.get(index), count))
}

/// Which child a border has.
fn child_of(around: &Ref<Border>) -> String {
    around.child().map_or(String::new(), |child| format!("{:p}", &*child))
}

fn measure_size(operation: &Operation, size: usize) {
    let steps = operation.steps.len().max(1);
    let times = variable("GATE_TIMES").and_then(|times| times.trim().parse().ok()).unwrap_or(operation.times).max(1).next_multiple_of(steps);
    let place = Place::open();
    let window = &place.shown.window;
    place.settle();
    let empty = allocated();

    // The start: the content is built and shown.
    let mut start = Frame::default();
    let mut stage = None;
    let first = place.frame(|| {
        let built = (operation.build)(&place, size);
        window.set_content(Some(Control::boxed(&built.content)));
        stage = Some(built);
    });
    let stage = stage.expect("a content");
    start.add(first);
    for _ in 0..SETTLE_FRAMES {
        start.add(place.frame(|| ()));
    }
    let shown = allocated();

    // What each operation took with all its frames, and the frames that a window received by it.
    let run = |from: usize, times: usize| -> Vec<(Frame, u32)> {
        (from..from + times)
            .map(|time| {
                let mut all = Frame::default();
                let drawn = place.frames.load(Ordering::SeqCst);
                for frame in 0..operation.every {
                    all.add(place.frame(|| {
                        if frame == 0 {
                            (stage.step)(&place, time);
                        }
                    }));
                }
                (all, place.frames.load(Ordering::SeqCst) - drawn)
            })
            .collect()
    };
    let warm_up = WARM_UP.min(times).next_multiple_of(steps);
    run(0, warm_up);
    let before = allocated();
    let measured = run(warm_up, times);
    let after = allocated();

    // The content goes, with what was made for it.
    window.set_content(None);
    drop(stage);
    place.settle();
    place.settle();
    let left = allocated();

    let bytes = |to: usize, from: usize| to as i64 - from as i64;
    for step in 0..steps {
        let each: Vec<_> = measured.iter().skip(step).step_by(steps).copied().collect();
        let row = |count: fn(&Frame) -> u64| {
            let mut counts: Vec<_> = each.iter().map(|(frame, _)| count(frame)).collect();
            counts.sort_unstable();
            let mean = counts.iter().sum::<u64>() / counts.len() as u64;
            (mean, counts[counts.len() / 2], counts[counts.len() - 1])
        };
        let (ui, ui_middle, ui_most) = row(|frame| frame.ui.instructions);
        let (render, render_middle, render_most) = row(|frame| frame.render.instructions);
        let name = match operation.steps.get(step) {
            Some(step) => format!("{}, {step}", operation.name),
            None => String::from(operation.name),
        };
        println!(
            "GATE {{\"bench\":\"operations/{name}[{size}]\",\"operation\":\"{name}\",\"size\":{size},\"follows\":\"{follows}\",\
             \"times\":{times},\"frames\":{frames},\"rendered\":{rendered},\"woken\":{woken},\"ticks\":{ticks},\"ui_instructions\":{ui},\"ui_middle\":{ui_middle},\"ui_most\":{ui_most},\
             \"render_instructions\":{render},\"render_middle\":{render_middle},\"render_most\":{render_most},\"start_ui_instructions\":{},\
             \"start_render_instructions\":{},\"held_bytes\":{},\"growth_bytes\":{},\"grown_bytes\":{},\"left_bytes\":{}{}}}",
            start.ui.instructions,
            start.render.instructions,
            bytes(shown, empty),
            bytes(after, before) / times as i64,
            bytes(after, before),
            bytes(left, empty),
            counting::surface_fields(),
            follows = if operation.follows == Change { "change" } else { "size" },
            times = each.len(),
            frames = each.len() * operation.every,
            rendered = each.iter().map(|(_, drawn)| drawn).sum::<u32>(),
            woken = each.iter().map(|(frame, _)| frame.woken).sum::<u32>(),
            ticks = each.iter().map(|(frame, _)| frame.ticks).sum::<u32>(),
        );
    }
}

impl Frame {
    fn add(&mut self, more: Frame) {
        self.ui += more.ui;
        self.render += more.render;
        self.woken += more.woken;
        self.ticks += more.ticks;
    }
}

// --- what the contents are made of ---------------------------------------------------------------

fn brush(argb: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)))
}

const COLORS: [u32; 6] = [0xFF2563EB, 0xFF16A34A, 0xFFDC2626, 0xFF9333EA, 0xFFEA580C, 0xFF0891B2];

fn color(index: usize) -> Rc<dyn IBrush> {
    brush(COLORS[index % COLORS.len()])
}

/// A color that no other operation gives, and no content has.
fn fresh(time: usize) -> Rc<dyn IBrush> {
    brush(0xFF10_1010 + (time as u32 * 0x01_0307 & 0x7F_7F7F))
}

fn text(size: f64, value: &str) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_font_size(size);
    text.set_text(Some(value));
    text
}

/// A tile of a wall, and what is changed of it: a box around a label and a line of a dot and a value,
/// six elements.
#[derive(Clone)]
struct Tile {
    tile: Ref<Border>,
    name: Ref<TextBlock>,
    spot: Ref<Border>,
}

/// The elements of a tile.
const TILE: usize = 6;
const COLUMNS: usize = 200;

impl Tile {
    fn new(index: usize) -> Tile {
        let name = text(2.0, &format!("{index:05}"));
        let spot = Border::new();
        spot.set_width(1.0);
        spot.set_height(1.0);
        spot.set_background(Some(color(index + 1)));
        let line = StackPanel::new();
        line.set_orientation(Orientation::Horizontal);
        line.children().add(&spot);
        line.children().add(text(2.0, &format!("{:03}", index % 1000)));
        let content = StackPanel::new();
        content.children().add(&name);
        content.children().add(&line);
        let tile = Border::new();
        tile.set_width(5.0);
        tile.set_height(5.0);
        tile.set_background(Some(color(index)));
        tile.set_child(&content);
        Canvas::set_left(&tile, (index % COLUMNS * 6) as f64);
        Canvas::set_top(&tile, (index / COLUMNS * 6) as f64);
        Tile { tile, name, spot }
    }
}

/// A canvas of tiles with so many elements in all.
fn wall(elements: usize) -> (Ref<Canvas>, Rc<Vec<Tile>>) {
    let canvas = Canvas::new();
    let tiles: Vec<_> = (0..(elements / TILE).max(1)).map(Tile::new).collect();
    tiles.iter().for_each(|tile| { canvas.children().add(&tile.tile); });
    (canvas, Rc::new(tiles))
}

/// Another one of them each time, in no order.
fn one<T>(of: &[T], number: usize) -> &T {
    &of[number * 7919 % of.len()]
}

/// A form of themed controls: a label, a text box, a check box, a button and a slider in a row.
fn form(rows: usize) -> Ref<Control> {
    let panel = StackPanel::new();
    for index in 0..rows {
        let input = TextBox::new();
        input.set_text(Some(&format!("value {index}")));
        input.set_width(160.0);
        let check = CheckBox::new();
        check.set_content(Some(Rc::new(String::from("Enabled")) as BoxedValue));
        let slider = Slider::new();
        slider.set_width(120.0);
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.children().add(text(12.0, &format!("Record {index}")));
        row.children().add(&input);
        row.children().add(&check);
        row.children().add(button(index));
        row.children().add(&slider);
        panel.children().add(&row);
    }
    panel.upcast()
}

fn button(index: usize) -> Ref<Button> {
    let button = Button::new();
    button.set_content(Some(Rc::new(format!("{index}")) as BoxedValue));
    button.set_width(40.0);
    button
}

/// `count` boxes 4 points wide and high in a canvas.
fn boxes(count: usize) -> (Ref<Canvas>, Rc<Vec<Ref<Border>>>) {
    let canvas = Canvas::new();
    let boxes: Vec<_> = (0..count)
        .map(|index| {
            let item = Border::new();
            item.set_width(4.0);
            item.set_height(4.0);
            item.set_background(Some(color(index)));
            Canvas::set_left(&item, (index % COLUMNS * 5) as f64);
            Canvas::set_top(&item, (index / COLUMNS * 5) as f64);
            canvas.children().add(&item);
            item
        })
        .collect();
    (canvas, Rc::new(boxes))
}

/// Boxes whose opacity and place change by transitions.
fn with_transitions(boxes: &[Ref<Border>], milliseconds: f64) {
    for item in boxes {
        let fade = DoubleTransition::new();
        fade.set_property(Some(Visual::opacity_property().as_property()));
        fade.set_duration(SignedDuration::from_milliseconds(milliseconds));
        let way = TransformOperationsTransition::new();
        way.set_property(Some(Visual::render_transform_property().as_property()));
        way.set_duration(SignedDuration::from_milliseconds(milliseconds));
        let (fade, way): (Rc<dyn ITransition>, Rc<dyn ITransition>) = (fade.into(), way.into());
        item.set_transitions(Some(Transitions::from_items([fade, way])));
    }
}

/// Starts the transitions of [`with_transitions`], there or back.
fn fade_and_move(boxes: &[Ref<Border>], is_there: bool) {
    let (opacity, place) = if is_there { (0.2, "translateX(240px)") } else { (1.0, "translateX(0px)") };
    let place: Rc<dyn ITransform> = TransformOperations::parse(place).expect("a transform");
    for item in boxes {
        item.set_opacity(opacity);
        item.set_render_transform(Some(place.clone()));
    }
}

/// Boxes that fade and move by key frames, which the render thread goes through without the UI
/// thread. With `is_paused` a controller holds all of them still from the beginning: nothing moves,
/// and no frame should be asked for.
fn animated_boxes(place: &Place, count: usize, is_paused: bool) -> Stage {
    let (canvas, boxes) = boxes(count);
    let compositor = place.compositor.clone();
    let controller = is_paused.then(|| compositor.create_animation_controller());
    Stage::new(&canvas, move |_, time| {
        if time > 0 {
            return;
        }
        let fade = compositor.create_scalar_key_frame_animation();
        [(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)].into_iter().for_each(|(at, opacity)| fade.insert_key_frame(at, opacity));
        fade.set_duration(Duration::from_secs(2));
        fade.set_iteration_behavior(AnimationIterationBehavior::Forever);
        for item in boxes.iter() {
            let visual = ElementComposition::get_element_visual(item).expect("the box is shown");
            let from = visual.offset();
            let way = compositor.create_vector3d_key_frame_animation();
            [(0.0, 0.0), (0.5, 60.0), (1.0, 0.0)]
                .into_iter()
                .for_each(|(at, right)| way.insert_key_frame(at, Vector3D::new(from.x + right, from.y, from.z)));
            way.set_duration(Duration::from_secs(2));
            way.set_iteration_behavior(AnimationIterationBehavior::Forever);
            match &controller {
                Some(controller) => {
                    visual.start_animation_with_controller("Opacity", &*fade, controller);
                    visual.start_animation_with_controller("Offset", &*way, controller);
                }
                None => {
                    visual.start_animation("Opacity", &*fade);
                    visual.start_animation("Offset", &*way);
                }
            }
        }
        if let Some(controller) = &controller {
            controller.pause();
        }
    })
}

/// A still page with a part of progress bars that do not know how far they are: their animations never end. The part was shown before it
/// is hidden, so that they have begun.
fn progress_bars(count: usize, is_hidden: bool) -> Stage {
    let part = StackPanel::new();
    for _ in 0..count {
        let bar = ProgressBar::new();
        bar.set_is_indeterminate(true);
        part.children().add(&bar);
    }
    let page = StackPanel::new();
    page.children().add(&text(12.0, "a page"));
    page.children().add(&part);
    Stage::new(&page, move |_, time| {
        if time == 0 {
            part.set_is_visible(!is_hidden);
        }
    })
}

/// [`boxes`] with a border, which shows the brush a style gives it.
fn bordered_boxes(count: usize) -> (Ref<Canvas>, Rc<Vec<Ref<Border>>>) {
    let (canvas, boxes) = boxes(count);
    boxes.iter().for_each(|item| item.set_border_thickness(Thickness::uniform(1.0)));
    (canvas, boxes)
}

/// A change of one tile of a wall.
fn of_a_tile(elements: usize, change: impl Fn(&Tile, usize) + 'static) -> Stage {
    let (canvas, tiles) = wall(elements);
    Stage::new(&canvas, move |_, time| change(one(&tiles, time), time))
}

/// The controls in a row of a [`form`].
const ROW: usize = 5;

/// A control over a form of ten rows, which a popup of the control covers.
fn above_a_form(control: &Ref<impl ObjectType + Upcast<Control>>) -> Ref<StackPanel> {
    let control: Ref<Control> = control.clone().upcast();
    control.set_horizontal_alignment(HorizontalAlignment::Left);
    let panel = StackPanel::new();
    panel.children().add(&control);
    panel.children().add(form(10));
    panel
}

fn string(value: &str) -> Option<BoxedValue> {
    Some(Rc::new(String::from(value)) as BoxedValue)
}

fn menu_item(header: &str) -> Ref<MenuItem> {
    let item = MenuItem::new();
    item.set_header(string(header));
    item
}

/// A row of a table.
struct Record {
    id: i32,
    name: String,
    value: String,
}

ferro_model!(Record, |b| b
    .read_only::<Value<i32>>("Id", |record| record.id)
    .read_only::<Value<String>>("Name", |record| record.name.clone())
    .read_only::<Value<String>>("Value", |record| record.value.clone()));

impl Record {
    /// Its name and its value are in no order.
    fn new(index: usize) -> Rc<Record> {
        Model::new_model(Record {
            id: index as i32,
            name: format!("Record {:05}", index * 7919 % 100_003),
            value: format!("{}", index * 104_729 % 9_973),
        })
    }
}

fn is_odd(number: usize) -> bool {
    number % 2 == 1
}

fn scroller(content: &Ref<impl ObjectType + Upcast<Control>>) -> Ref<ScrollViewer> {
    let scroller = ScrollViewer::new();
    let content: Ref<Control> = content.clone().upcast();
    scroller.set_content(Some(Control::boxed(&content)));
    scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
    scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scroller
}

/// A list of `values` whose rows are made by a template.
fn list_of(values: &Rc<FerroList<i32>>) -> Ref<ListBox> {
    let list = ListBox::new();
    list.set_items_source(Some(ItemsSource::from(values.clone())));
    list.set_item_template(Some(FuncDataTemplate::for_type::<i32>(
        |value, _| {
            let row = StackPanel::new();
            row.set_orientation(Orientation::Horizontal);
            let spot = Border::new();
            spot.set_width(8.0);
            spot.set_height(8.0);
            spot.set_background(Some(color(*value as usize)));
            row.children().add(&spot);
            row.children().add(text(12.0, &format!("Row {value}")));
            Some(row.upcast())
        },
        true,
    )));
    list
}

/// A list that is scrolled to the item at three quarters of it, in which an item is put at `index` and taken out again.
fn item_of_a_scrolled_list(size: usize, index: usize) -> Stage {
    let values = numbers(size);
    let list = list_of(&values);
    let shown = list.clone();
    Stage::new(&list.clone(), move |_, time| {
        if time == 0 {
            list.scroll_into_view((size / 4 * 3) as i32);
        }
        if is_odd(time) { values.remove_at(index) } else { values.insert(index, (size + time) as i32) }
    })
    .seen(move |_, _| shown.item_count().to_string())
}

fn numbers(count: usize) -> Rc<FerroList<i32>> {
    Rc::new(FerroList::from_items(0..count as i32))
}

/// Boxes in one another, a child for each depth.
fn nest(depth: usize, innermost: &Ref<Control>, each: impl Fn(&Ref<Border>, usize)) -> Ref<Control> {
    let mut content = innermost.clone();
    for level in 0..depth {
        let around = Border::new();
        around.set_child(&content);
        each(&around, level);
        content = around.upcast();
    }
    content
}

const FEW: &[usize] = &[1_000, 10_000, 100_000];
const PAIR: &[usize] = &[1_000, 4_000];
const LARGE_PAIR: &[usize] = &[4_000, 16_000];
const SMALL_PAIR: &[usize] = &[100, 400];

macro_rules! operations {
    ($($test:ident: $name:literal $([$($step:literal),+])?, $sizes:expr, $follows:expr, $every:expr, $times:expr, $build:expr;)*) => {
        $(
            #[test]
            #[ignore = "an operation of the gate: run in an optimised build with --ignored --nocapture --test-threads=1"]
            fn $test() {
                measure(&Operation { name: $name, sizes: $sizes, follows: $follows, every: $every, steps: &[$($($step),+)?], times: $times, build: $build });
            }
        )*

        /// Every operation can be told from the others by the gate.
        #[test]
        fn names_are_unique() {
            let mut names = [$($name),*];
            names.sort_unstable();
            assert!(names.windows(2).all(|pair| pair[0] != pair[1]));
        }
    };
}

operations! {
    // What a user does, with the pointer and the keyboard, in the controls of the theme.
    a_window_of_controls: "a window of controls" ["open", "close"], &[1_000], Whole, 6, 24, |_, size| {
        let open: RefCell<Option<Shown>> = RefCell::new(None);
        Stage::new(&Border::new(), move |place, _| match open.take() {
            Some(shown) => shown.window.close(),
            None => { open.replace(Some(place.window(&scroller(&form(size / ROW)).upcast()))); }
        })
    };
    a_menu: "a menu" ["open", "close"], &[10, 40], Whole, 12, 24, |_, size| {
        let menu = Menu::new();
        let tops: Vec<_> = ["File", "Edit", "View", "Help"].map(|name| {
            let top = menu_item(name);
            (0..size).for_each(|index| { top.items().add(Some(Control::boxed(&menu_item(&format!("{name} {index}"))))); });
            menu.items().add(Some(Control::boxed(&top)));
            top
        }).into();
        let shown = tops[0].clone();
        Stage::new(&above_a_form(&menu), move |place, _| place.click_on(&tops[0])).seen(move |_, _| shown.is_sub_menu_open().to_string())
    };
    a_combo_box: "a combo box" ["open", "close"], &[10, 1_000], Change, 12, 24, |_, size| {
        // Its list is virtualized.
        let combo = ComboBox::new();
        combo.set_width(200.0);
        combo.set_items_source(Some(ItemsSource::from(numbers(size))));
        combo.set_selected_index(2);
        let shown = combo.clone();
        Stage::new(&above_a_form(&combo), move |place, _| place.click_on(&combo)).seen(move |_, _| shown.is_drop_down_open().to_string())
    };
    a_flyout: "a flyout" ["open", "close"], &[10, 40], Whole, 12, 24, |_, size| {
        let flyout = Flyout::new();
        flyout.set_content(Some(Control::boxed(&form(size / ROW))));
        let opener = button(0);
        opener.set_flyout(&flyout);
        let shown = flyout.clone();
        Stage::new(&above_a_form(&opener), move |place, time| {
            // It closes when the user clicks beside it.
            if is_odd(time) { place.click(Point::new(WIDTH - 40.0, HEIGHT - 40.0)) } else { place.click_on(&opener) }
        })
        .seen(move |_, _| shown.is_open().to_string())
    };
    a_row_clicked: "a row clicked", &[1_000, 10_000], Change, 6, 24, |_, size| {
        let list = list_of(&numbers(size));
        let shown = list.clone();
        Stage::new(&list, move |place, time| place.click(Point::new(60.0, 20.0 + (time * 7 % 20 * 36) as f64)))
            .seen(move |_, _| shown.selected_index().to_string())
    };
    a_wheel_over_a_list: "a wheel over a list", &[1_000, 10_000], Change, 1, 120, |_, size| {
        Stage::new(&list_of(&numbers(size)), move |place, time| place.wheel(Point::new(300.0, 300.0), if time % 120 < 60 { -1.0 } else { 1.0 }))
    };
    a_page_of_a_list: "a page of a list", &[1_000, 10_000], Change, 6, 24, |_, size| {
        // The key for a page, from a selected row on.
        let list = list_of(&numbers(size));
        let shown = list.clone();
        Stage::new(&list, move |place, time| if time == 0 { place.click(Point::new(60.0, 20.0)) } else { place.key(Key::PageDown) })
            .seen(move |_, _| shown.scroll().and_then(|scroll| scroll.cast::<ScrollViewer>()).map_or(0.0, |scroll| scroll.offset().y).to_string())
    };
    a_box_checked: "a box checked", &[100, 1_000], Change, 12, 24, |_, size| {
        let content = scroller(&form(size / ROW));
        let below = content.clone();
        let boxes: std::cell::OnceCell<Vec<Ref<CheckBox>>> = std::cell::OnceCell::new();
        Stage::new(&content, move |place, time| {
            // Twelve rows are in the window at every size.
            let boxes = boxes.get_or_init(|| below.get_visual_descendants().filter_map(|visual| visual.cast::<CheckBox>()).take(12).collect());
            place.click_on(&boxes[time * 5 % boxes.len()]);
        })
    };
    a_node: "a node of a tree" ["expand", "collapse"], &[10, 100], Whole, 12, 24, |_, size| {
        // Each node is expanded for the first time.
        let tree = TreeView::new();
        let nodes: Vec<_> = (0..WARM_UP + 24).map(|index| {
            let node = TreeViewItem::new();
            node.set_header(string(&format!("Node {index}")));
            node.set_items_source(Some(ItemsSource::from_items((0..size).map(|child| string(&format!("Leaf {child}"))))));
            tree.items().add(Some(Control::boxed(&node)));
            node
        }).collect();
        let shown = nodes.clone();
        Stage::new(&tree, move |place, time| {
            let node = &nodes[time / 2 % nodes.len()];
            if !is_odd(time) {
                node.focus();
            }
            place.key(if is_odd(time) { Key::Left } else { Key::Right });
        })
        .seen(move |_, time| shown[time / 2 % shown.len()].is_expanded().to_string())
    };
    a_sort: "a sort of a table" ["ascending", "descending", "none"], &[1_000, 10_000], Whole, 6, 24, |_, size| {
        let table = TableView::new();
        for path in ["Id", "Name", "Value"] {
            let column = TableViewTextColumn::new();
            let binding: Rc<dyn BindingBase> = ReflectionBinding::new(path);
            column.set_binding(Some(AssignedBinding::new(binding)));
            column.set_header(string(path));
            table.columns().add(column.upcast());
        }
        table.set_can_user_sort_columns(true);
        table.set_items_source(Some(ItemsSource::from_items((0..size).map(|index| Some(Record::new(index) as BoxedValue)))));
        let shown = table.clone();
        Stage::new(&table.clone(), move |place, _| {
            let header = table.get_visual_descendants().filter_map(|visual| visual.cast::<TableViewColumnHeader>()).nth(1).expect("a header");
            place.click_on(&header);
        })
        .seen(move |_, _| format!("{:?}", shown.columns().get(1).sort_direction()))
    };
    a_tab: "a tab", &[50, 200], Whole, 12, 24, |_, size| {
        // Four pages with so many controls each.
        let tabs = TabControl::new();
        let pages: Vec<_> = (0..4).map(|index| {
            let page = TabItem::new();
            page.set_header(string(&format!("Page {index}")));
            page.set_content(Some(Control::boxed(&form(size / ROW))));
            tabs.items().add(Some(Control::boxed(&page)));
            page
        }).collect();
        let shown = tabs.clone();
        Stage::new(&tabs, move |place, time| place.click_on(&pages[(time + 1) % pages.len()])).seen(move |_, _| shown.selected_index().to_string())
    };
    a_drag: "a drag", PAIR, Change, 1, 120, |_, size| {
        // A card is dragged over a wall by the pointer.
        let (canvas, _tiles) = wall(size);
        let card = Thumb::new();
        card.set_width(120.0);
        card.set_height(80.0);
        card.set_background(Some(brush(0xFFFFFFFF)));
        let moved = card.clone();
        card.drag_delta(move |_, args| {
            Canvas::set_left(&moved, Canvas::get_left(&moved) + args.vector.x);
            Canvas::set_top(&moved, Canvas::get_top(&moved) + args.vector.y);
        });
        Canvas::set_left(&card, 40.0);
        Canvas::set_top(&card, 40.0);
        canvas.children().add(&card);
        let shown = card.clone();
        Stage::new(&canvas, move |place, time| {
            if time == 0 {
                place.pointer(RawPointerEventType::Move, Point::new(100.0, 80.0));
                place.pointer(RawPointerEventType::LeftButtonDown, Point::new(100.0, 80.0));
            }
            let step = if time % 80 < 40 { time % 80 } else { 80 - time % 80 } as f64;
            place.pointer_with(RawPointerEventType::Move, Point::new(104.0 + step * 7.0, 82.0 + step * 3.0), true);
        })
        .seen(move |_, _| Canvas::get_left(&shown).to_string())
    };
    a_splitter: "a drag of a splitter", &[50, 200], Whole, 1, 60, |_, size| {
        // A form on each side of the splitter.
        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("*,8,*").expect("columns"));
        let splitter = GridSplitter::new();
        let panes: [Ref<Control>; 3] = [scroller(&form(size / ROW / 2)).upcast(), splitter.clone().upcast(), scroller(&form(size / ROW / 2)).upcast()];
        for (index, pane) in panes.iter().enumerate() {
            Grid::set_column(pane, index as i32);
            grid.children().add(pane);
        }
        let shown = splitter.clone();
        Stage::new(&grid, move |place, time| {
            let middle = Point::new(WIDTH / 2.0, HEIGHT / 2.0);
            if time == 0 {
                place.pointer(RawPointerEventType::Move, middle);
                place.pointer(RawPointerEventType::LeftButtonDown, middle);
            }
            let step = if time % 40 < 20 { time % 40 } else { 40 - time % 40 } as f64;
            place.pointer_with(RawPointerEventType::Move, Point::new(middle.x + 6.0 + step * 8.0, middle.y), true);
        })
        .seen(move |_, _| shown.bounds().x.to_string())
    };

    // One change in a tree: the same count in a tree of 1,000, 10,000 and 100,000 elements.
    nothing: "nothing", FEW, Change, 1, 60, |_, size| of_a_tile(size, |_, _| ());
    a_text: "a text", FEW, Change, 1, 60, |_, size| of_a_tile(size, |tile, time| tile.name.set_text(Some(&format!("{:05}", time * 31 % 99_991))));
    a_fill: "a fill", FEW, Change, 1, 60, |_, size| of_a_tile(size, |tile, time| tile.tile.set_background(Some(fresh(time))));
    a_move: "a move", FEW, Change, 1, 60, |_, size| of_a_tile(size, |tile, time| Canvas::set_left(&tile.tile, (time * 13 % 1_200) as f64));
    a_width: "a width", FEW, Change, 1, 60, |_, size| of_a_tile(size, |tile, time| tile.spot.set_width(2.0 + (time % 3) as f64));
    an_opacity: "an opacity", FEW, Change, 1, 60, |_, size| {
        // The tile gets an opacity, and is without one again.
        of_a_tile(size, |tile, time| tile.tile.set_opacity(if tile.tile.opacity() == 1.0 { 0.4 + (time % 5) as f64 * 0.1 } else { 1.0 }))
    };
    a_transform: "a transform", FEW, Change, 1, 60, |_, size| {
        of_a_tile(size, |tile, time| {
            let offset = TranslateTransform::with_offset((time % 7) as f64, 1.0);
            tile.tile.set_render_transform(Some(offset.into()));
        })
    };
    a_clip: "a clip", FEW, Change, 1, 60, |_, size| {
        // The spot of each tile is beside it, over the tile before: the clip cuts it.
        let (canvas, tiles) = wall(size);
        tiles.iter().for_each(|tile| tile.spot.set_margin(Thickness::new(-2.0, 0.0, 0.0, 0.0)));
        Stage::new(&canvas, move |_, time| {
            let tile = &one(&tiles, time + 1).tile;
            tile.set_clip_to_bounds(!tile.clip_to_bounds());
        })
    };
    a_shadow: "a shadow", FEW, Change, 1, 60, |_, size| {
        of_a_tile(size, |tile, time| {
            let shadow = BoxShadow { offset_y: 1.0, blur: 2.0 + (time % 3) as f64, color: Color::from_uint32(0x60000000), ..BoxShadow::default() };
            tile.tile.set_box_shadow(BoxShadows::new(shadow));
        })
    };
    a_child: "a child" ["out", "in"], FEW, Change, 1, 60, |_, size| {
        // A tile leaves the tree, and comes back last with the next one.
        let (canvas, _tiles) = wall(size);
        let out: RefCell<Option<Ref<Control>>> = RefCell::new(None);
        let children = canvas.children();
        Stage::new(&canvas, move |_, time| match out.take() {
            Some(back) => { children.add(&back); }
            None => {
                let child = children.get(time * 7919 % children.count());
                children.remove(&child);
                out.replace(Some(child));
            }
        })
    };
    a_visibility: "a visibility", FEW, Change, 1, 60, |_, size| of_a_tile(size, |tile, _| tile.tile.set_is_visible(!tile.tile.is_visible()));
    a_class: "a class", FEW, Change, 1, 60, |_, size| {
        let (canvas, tiles) = wall(size);
        tiles.iter().for_each(|tile| tile.tile.set_border_thickness(Thickness::uniform(1.0)));
        for (index, name) in ["hot", "cold", "dim"].into_iter().enumerate() {
            let fill = Setter::new(Border::border_brush_property(), Some(fresh(index)));
            canvas.styles().add(&Style::with_setters(Selectors::of_type::<Border>().class(name), [fill]));
        }
        let shown = tiles.clone();
        Stage::new(&canvas, move |_, time| {
            let classes = one(&tiles, time).tile.classes();
            classes.set("hot", !classes.contains("hot"));
        })
        .seen(move |_, time| one(&shown, time).tile.border_brush().is_some().to_string())
    };
    an_unused_resource: "an unused resource", FEW, Change, 1, 60, |_, size| {
        // Nobody follows the resource.
        let (canvas, _tiles) = wall(size);
        let resources = canvas.resources();
        let shown = resources.clone();
        Stage::new(&canvas, move |_, time| resources.set("Unused", Some(Rc::new(time as i32) as BoxedValue)))
            .seen(move |_, _| format!("{:?}", shown.get(&"Unused".into()).and_then(|value| value.downcast_ref::<i32>().copied())))
    };
    a_z_index: "a z-index", PAIR, Whole, 1, 60, |_, size| {
        // Each box lies under its neighbours, until it comes above them.
        let (canvas, boxes) = boxes(size);
        boxes.iter().for_each(|item| item.set_width(8.0));
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| one(&boxes, time).set_z_index(1 + (time % 3) as i32)).seen(move |_, time| one(&shown, time).z_index().to_string())
    };
    a_size_that_all_see: "a size that all see", PAIR, Whole, 1, 60, |_, size| {
        // The padding above all of it: each tile is arranged at another place.
        let tiles = WrapPanel::new();
        (0..size / TILE).for_each(|index| { tiles.children().add(&Tile::new(index).tile); });
        let around = Border::new();
        around.set_child(&tiles);
        Stage::new(&around.clone(), move |_, time| around.set_padding(Thickness::uniform((time % 9) as f64)))
    };

    // A burst: a content of a size is replaced by another one, again and again.
    a_content: "a content", &[1_000, 4_000, 16_000], Whole, 4, 24, |_, size| {
        let around = Border::new();
        around.set_child(&wall(size).0);
        let shown = around.clone();
        Stage::new(&around.clone(), move |_, _| around.set_child(&wall(size).0)).seen(move |_, _| child_of(&shown))
    };
    a_form: "a form", &[20, 80], Whole, 4, 24, |_, size| {
        let around = Border::new();
        around.set_child(&form(size));
        let shown = around.clone();
        Stage::new(&around.clone(), move |_, _| around.set_child(&form(size))).seen(move |_, _| child_of(&shown))
    };
    a_content_that_comes_back: "a content that comes back", LARGE_PAIR, Whole, 4, 24, |_, size| {
        // Two contents that are kept, as the pages of a tab control.
        let around = Border::new();
        let pages = [wall(size).0, wall(size).0];
        around.set_child(&pages[0]);
        let shown = around.clone();
        Stage::new(&around.clone(), move |_, time| around.set_child(&pages[time % 2])).seen(move |_, _| child_of(&shown))
    };
    nothing_after_a_burst: "nothing after a burst", LARGE_PAIR, Change, 1, 120, |place, size| {
        // A large content was there and has gone: the frames after it are those of a small one.
        let burst = wall(size).0;
        place.shown.window.set_content(Some(Control::boxed(&burst)));
        place.settle();
        of_a_tile(TILE, |tile, time| tile.name.set_text(Some(&format!("{:05}", time * 31 % 99_991))))
    };

    changes_that_stay: "changes that stay", PAIR, Change, 1, 240, |_, size| {
        // Two hundred boxes get another fill in every frame, and one more box gets one that it keeps: what the frame leaves is that one.
        const BUSY: usize = 200;
        let (canvas, boxes) = boxes(size);
        Stage::new(&canvas, move |_, time| {
            boxes[..BUSY].iter().enumerate().for_each(|(index, item)| item.set_background(Some(color(index + time))));
            boxes[BUSY + time % (size - BUSY)].set_background(Some(fresh(time)));
        })
    };

    // Windows.
    a_window: "a window" ["open", "close"], SMALL_PAIR, Whole, 6, 24, |_, size| {
        let open: RefCell<Option<Shown>> = RefCell::new(None);
        Stage::new(&Border::new(), move |place, time| {
            if let Some(shown) = open.take() {
                shown.window.close();
            }
            if !is_odd(time) {
                open.replace(Some(place.window(&wall(size).0.upcast())));
            }
        })
    };
    one_of_many_windows: "one of many windows", &[4, 16], Change, 1, 60, |place, size| {
        let windows = Windows::open(place, size);
        Stage::new(&Border::new(), move |_, time| one(&windows.texts, time).set_text(Some(&format!("{time}"))))
    };
    all_of_many_windows: "all of many windows", &[4, 16], Whole, 1, 60, |place, size| {
        let windows = Windows::open(place, size);
        Stage::new(&Border::new(), move |_, time| windows.texts.iter().for_each(|text| text.set_text(Some(&format!("{time}")))))
    };
    a_popup: "a popup" ["open", "close"], &[10, 40], Whole, 6, 24, |_, size| {
        let target = Border::new();
        target.set_width(100.0);
        target.set_height(20.0);
        let popup = Popup::new();
        popup.set_placement_target(&target);
        popup.set_child(&form(size));
        let panel = StackPanel::new();
        panel.children().add(&target);
        panel.children().add(&popup);
        Stage::new(&panel, move |_, _| popup.set_is_open(!popup.is_open()))
    };
    a_resize: "a resize", PAIR, Whole, 1, 60, |_, size| {
        let tiles = WrapPanel::new();
        (0..size / TILE).for_each(|index| { tiles.children().add(&Tile::new(index).tile); });
        Stage::new(&tiles, |place, time| {
            let step = if time % 40 < 20 { time % 40 } else { 40 - time % 40 } as f64;
            place.shown.resize(WIDTH - 8.0 * step, HEIGHT - 4.0 * step);
        })
    };
    a_resize_of_a_form: "a resize of a form", &[20, 80], Whole, 1, 60, |_, size| {
        Stage::new(&scroller(&form(size)), |place, time| {
            let step = if time % 40 < 20 { time % 40 } else { 40 - time % 40 } as f64;
            place.shown.resize(WIDTH - 8.0 * step, HEIGHT - 4.0 * step);
        })
    };

    // Lists.
    a_scroll: "a scroll", &[1_000, 100_000], Change, 1, 120, |_, size| scrolled_list(size, 23.0);
    a_scroll_by_a_page: "a scroll by a page", &[1_000, 100_000], Change, 1, 60, |_, size| scrolled_list(size, 731.0);
    a_scroll_of_a_content: "a scroll of a content", PAIR, Change, 1, 120, |_, size| {
        // Not virtualized: all of it is laid out, and most of it is not seen.
        let rows = StackPanel::new();
        for index in 0..size / 4 {
            let row = Border::new();
            row.set_height(24.0);
            row.set_background(Some(color(index)));
            row.set_child(text(12.0, &format!("Row {index}")));
            rows.children().add(&row);
        }
        let scroller = scroller(&rows);
        Stage::new(&scroller.clone(), move |_, time| scroller.set_offset(Vector::new(0.0, (time * 23 % 4_000) as f64)))
    };
    an_item_first: "an item first", &[1_000, 10_000], Change, 1, 60, |_, size| {
        let values = numbers(size);
        Stage::new(&list_of(&values), move |_, time| {
            values.insert(0, (size + time) as i32);
            values.remove_at(values.count() - 1);
        })
    };
    an_item_replaced: "an item replaced", &[1_000, 10_000], Change, 1, 60, |_, size| {
        let values = numbers(size);
        Stage::new(&list_of(&values), move |_, time| values.set(time % 20, (size + time) as i32))
    };
    an_item_moved: "an item moved", &[1_000, 10_000], Change, 1, 60, |_, size| {
        let values = numbers(size);
        Stage::new(&list_of(&values), move |_, time| values.move_item(time % 20, (time + 7) % 20))
    };
    items_replaced: "items replaced", &[1_000, 10_000], Change, 2, 30, |_, size| {
        let list = list_of(&numbers(size));
        Stage::new(&list.clone(), move |_, time| {
            let from = ((time + 1) * size) as i32;
            list.set_items_source(Some(ItemsSource::from(Rc::new(FerroList::from_items(from..from + size as i32)))));
        })
    };
    an_item_of_a_panel: "an item of a panel", SMALL_PAIR, Whole, 1, 60, |_, size| {
        // Without virtualization: all rows are there, and those after the item move.
        let values = numbers(size);
        let items = ItemsControl::new();
        items.set_items_source(Some(ItemsSource::from(values.clone())));
        items.set_items_panel(FuncTemplate::new(|| Some(StackPanel::new().upcast::<Panel>())));
        Stage::new(&items, move |_, time| {
            values.insert(3, (size + time) as i32);
            values.remove_at(values.count() - 1);
        })
    };
    a_selection: "a selection", &[1_000, 10_000], Change, 1, 60, |_, size| {
        let list = list_of(&numbers(size));
        Stage::new(&list.clone(), move |_, time| list.set_selected_index((time * 7 % 20) as i32))
    };
    a_selection_of_everything: "a selection of everything" ["everything", "one"], &[1_000, 10_000], Whole, 6, 24, |_, size| {
        // Every item is selected, and a click then selects one row alone.
        let list = list_of(&numbers(size));
        list.set_selection_mode(SelectionMode::MULTIPLE);
        let shown = list.clone();
        Stage::new(&list.clone(), move |place, time| {
            if is_odd(time) { place.click(Point::new(60.0, 20.0 + (time * 7 % 20 * 36) as f64)) } else { list.select_all() }
        })
        .seen(move |_, _| shown.selected_items().map_or(0, |items| items.0.count()).to_string())
    };
    a_jump_in_a_list: "a jump in a list" ["to the end", "to the start"], &[1_000, 10_000], Change, 6, 24, |_, size| {
        let list = list_of(&numbers(size));
        Stage::new(&list.clone(), move |_, time| list.scroll_into_view(if is_odd(time) { 0 } else { size as i32 - 1 }))
    };
    an_item_above_the_view: "an item above the view" ["in", "out"], &[1_000, 10_000], Change, 2, 48, |_, size| {
        item_of_a_scrolled_list(size, size / 2)
    };
    an_item_in_the_view: "an item in the view" ["in", "out"], &[1_000, 10_000], Change, 2, 48, |_, size| {
        // The row the list was scrolled to is the last one that is seen.
        item_of_a_scrolled_list(size, size / 4 * 3 - 5)
    };

    // What the compositor keeps apart: lists of drawings, clips, opacities.
    children_around_a_list: "children around a list" ["one less", "one more"], &[24, 47, 48, 96], Change, 1, 60, |_, size| {
        // A panel has as many children, and one more.
        let (canvas, boxes) = boxes(size + 1);
        let children = canvas.children();
        let last = boxes[size].clone();
        Stage::new(&canvas, move |_, _| {
            if children.count() > size { children.remove(&last); } else { children.add(&last); }
        })
    };
    visuals_around_a_list: "visuals around a list", &[24, 47, 48, 96], Change, 1, 60, |_, size| {
        // As many children have a visual of their own, and one more.
        let (canvas, boxes) = boxes(400);
        boxes.iter().take(size).for_each(|item| item.set_opacity(0.5));
        let last = boxes[size].clone();
        Stage::new(&canvas, move |_, _| last.set_opacity(if last.opacity() == 1.0 { 0.5 } else { 1.0 }))
    };
    items_of_a_clip: "items of a clip", &[16, 31, 32, 64], Change, 1, 60, |_, size| {
        // A clip holds as many drawings, and one more.
        let (canvas, boxes) = boxes(size + 1);
        canvas.set_width(400.0);
        canvas.set_height(3.0);
        canvas.set_clip_to_bounds(true);
        let children = canvas.children();
        let last = boxes[size].clone();
        let around = Canvas::new();
        around.children().add(&canvas);
        Stage::new(&around, move |_, _| {
            if children.count() > size { children.remove(&last); } else { children.add(&last); }
        })
    };
    nested_clips: "nested clips", &[8, 32], Change, 1, 60, |_, size| {
        let name = text(12.0, "0");
        let content = nest(size, &name.clone().upcast(), |around, level| {
            around.set_clip_to_bounds(true);
            around.set_padding(Thickness::uniform(2.0));
            around.set_background(Some(color(level)));
        });
        Stage::new(&content, move |_, time| name.set_text(Some(&format!("{time}"))))
    };
    nested_opacities: "nested opacities", &[8, 32], Whole, 1, 60, |_, size| {
        let name = text(12.0, "0");
        let content = nest(size, &name.clone().upcast(), |around, level| {
            around.set_opacity(0.95);
            around.set_padding(Thickness::uniform(2.0));
            around.set_background(Some(color(level)));
        });
        Stage::new(&content, move |_, time| name.set_text(Some(&format!("{time}"))))
    };
    a_clip_above: "a clip above", SMALL_PAIR, Whole, 1, 60, |_, size| {
        // The clip of a panel is taken away and given back.
        let (canvas, _boxes) = boxes(size);
        canvas.set_width(300.0);
        canvas.set_height(3.0);
        let around = Canvas::new();
        around.children().add(&canvas);
        Stage::new(&around, move |_, _| canvas.set_clip_to_bounds(!canvas.clip_to_bounds()))
    };
    an_opacity_above: "an opacity above", PAIR, Change, 1, 60, |_, size| {
        // The panel fades: nothing below it changes.
        let (canvas, _tiles) = wall(size);
        Stage::new(&canvas.clone(), move |_, time| canvas.set_opacity(0.5 + (time % 10) as f64 * 0.04))
    };
    a_visibility_above: "a visibility above" ["hide", "show"], PAIR, Whole, 2, 30, |_, size| {
        let (canvas, _tiles) = wall(size);
        let around = Border::new();
        around.set_child(&canvas);
        Stage::new(&around, move |_, _| canvas.set_is_visible(!canvas.is_visible()))
    };
    a_move_above: "a move above", PAIR, Change, 1, 60, |_, size| {
        // A panel is dragged over another one.
        let (canvas, _tiles) = wall(size);
        let around = Canvas::new();
        around.children().add(&canvas);
        Stage::new(&around, move |_, time| Canvas::set_left(&canvas, (time % 50) as f64))
    };
    over_a_panel_between_pixels: "over a panel that rests between pixels", PAIR, Change, 2, 60, |_, size| {
        // Something small, as a caret, changes over a panel that has moved and came to rest between two pixels of the window.
        let (canvas, _boxes) = boxes(size);
        let way = TranslateTransform::new();
        canvas.set_render_transform(Some(way.clone().into()));
        let caret = Border::new();
        caret.set_width(2.0);
        caret.set_height(16.0);
        Canvas::set_left(&caret, 301.0);
        Canvas::set_top(&caret, 3.0);
        let around = Canvas::new();
        around.children().add(&canvas);
        around.children().add(&caret);
        Stage::new(&around, move |_, time| {
            if time <= 5 {
                way.set_x(if time < 5 { time as f64 } else { 4.5 });
            }
            caret.set_background(Some(fresh(time)));
        })
    };
    a_pile: "a pile", PAIR, Whole, 1, 60, |_, size| {
        // Translucent boxes that all lie over one another, one of which is changed.
        let canvas = Canvas::new();
        let boxes: Vec<_> = (0..size)
            .map(|index| {
                let item = Border::new();
                item.set_width(200.0);
                item.set_height(100.0);
                item.set_background(Some(brush(0x10203040 + index as u32)));
                Canvas::set_left(&item, (index % 100) as f64);
                Canvas::set_top(&item, (index % 90) as f64);
                canvas.children().add(&item);
                item
            })
            .collect();
        Stage::new(&canvas, move |_, time| one(&boxes, time).set_background(Some(brush(0x10000000 + time as u32))))
    };
    below_a_blur: "below a blur", SMALL_PAIR, Whole, 1, 60, |_, size| {
        let (canvas, boxes) = boxes(size);
        canvas.set_width(1_000.0);
        canvas.set_height(200.0);
        canvas.set_effect(Some(Rc::new(ImmutableBlurEffect::new(4.0))));
        Stage::new(&canvas, move |_, time| one(&boxes, time).set_background(Some(fresh(time))))
    };
    below_a_mask: "below a mask", SMALL_PAIR, Whole, 1, 60, |_, size| {
        let (canvas, boxes) = boxes(size);
        canvas.set_width(1_000.0);
        canvas.set_height(200.0);
        canvas.set_opacity_mask(Some(brush(0x80000000)));
        Stage::new(&canvas, move |_, time| one(&boxes, time).set_background(Some(fresh(time))))
    };
    in_a_visual_brush: "in a visual brush", SMALL_PAIR, Whole, 1, 60, |_, size| {
        // A panel is drawn once more by a brush.
        let (canvas, boxes) = boxes(size);
        canvas.set_width(1_000.0);
        canvas.set_height(200.0);
        let copy = Border::new();
        copy.set_width(1_000.0);
        copy.set_height(200.0);
        let shown: Ref<Visual> = canvas.clone().upcast();
        copy.set_background(Some(VisualBrush::with_visual(&shown).into()));
        let panel = StackPanel::new();
        panel.children().add(&canvas);
        panel.children().add(&copy);
        Stage::new(&panel, move |_, time| one(&boxes, time).set_background(Some(fresh(time))))
    };

    // Animations.
    a_transition: "a transition", SMALL_PAIR, Whole, 12, 12, |_, size| {
        // All boxes fade within ten frames.
        let (canvas, boxes) = boxes(size);
        boxes.iter().for_each(|item| {
            let fade = DoubleTransition::new();
            fade.set_property(Some(Visual::opacity_property().as_property()));
            fade.set_duration(SignedDuration::from_milliseconds(166.0));
            let fade: Rc<dyn ITransition> = fade.into();
            item.set_transitions(Some(Transitions::from_items([fade])));
        });
        Stage::new(&canvas, move |_, time| boxes.iter().for_each(|item| item.set_opacity(if is_odd(time) { 1.0 } else { 0.4 })))
    };
    a_transition_of_a_fill: "a transition of a fill", SMALL_PAIR, Whole, 12, 12, |_, size| {
        let (canvas, boxes) = boxes(size);
        boxes.iter().for_each(|item| {
            let fade = BrushTransition::new();
            fade.set_property(Some(Border::background_property().as_property()));
            fade.set_duration(SignedDuration::from_milliseconds(166.0));
            let fade: Rc<dyn ITransition> = fade.into();
            item.set_transitions(Some(Transitions::from_items([fade])));
        });
        Stage::new(&canvas, move |_, time| boxes.iter().for_each(|item| item.set_background(Some(color(time)))))
    };
    animations: "animations", SMALL_PAIR, Whole, 1, 120, |_, size| {
        // A style with an animation that does not end.
        let animation = Animation::new();
        animation.set_duration(SignedDuration::from_seconds(1.0));
        animation.set_iteration_count(IterationCount::INFINITE);
        for (time, value) in [(0.0, 1.0_f64), (1.0, 0.2)] {
            let fade: Rc<dyn IAnimationSetter> = Setter::new(Visual::opacity_property(), value);
            animation.children().add(KeyFrame::with_key_time(SignedDuration::from_seconds(time), [fade]));
        }
        let (canvas, _boxes) = boxes(size);
        let pulse = Style::with_setters(Selectors::of_type::<Border>(), []);
        pulse.add_animation(&animation);
        canvas.styles().add(&pulse);
        Stage::new(&canvas, |_, _| ())
    };
    tiles_in_transition: "tiles in transition", &[500, 2_000], Whole, 1, 120, |_, size| {
        // All boxes fade and move by transitions that last longer than the measuring: each frame is one of their middle.
        let (canvas, boxes) = boxes(size);
        with_transitions(&boxes, 10_000.0);
        Stage::new(&canvas, move |_, time| {
            if time == 0 {
                fade_and_move(&boxes, true);
            }
        })
    };
    transitions_that_start_again: "transitions that start again", &[500, 2_000], Whole, 30, 8, |_, size| {
        // The same with the start and the end, to the other side each time.
        let (canvas, boxes) = boxes(size);
        with_transitions(&boxes, 400.0);
        Stage::new(&canvas, move |_, time| fade_and_move(&boxes, !is_odd(time)))
    };
    animations_of_the_compositor: "animations of the compositor", &[500, 5_000], Whole, 1, 120, |place, size| animated_boxes(place, size, false);
    paused_animations_of_the_compositor: "paused animations of the compositor", &[500, 5_000], Whole, 1, 120, |place, size| {
        animated_boxes(place, size, true)
    };
    a_progress_bar: "a progress bar", &[1, 100], Whole, 1, 120, |_, size| progress_bars(size, false);
    a_hidden_progress_bar: "a hidden progress bar", &[1, 100], Change, 1, 120, |_, size| progress_bars(size, true);

    // Input.
    a_hover: "a hover", &[50, 200], Change, 1, 60, |_, size| {
        // The pointer goes from button to button.
        let buttons = WrapPanel::new();
        (0..size).for_each(|index| { buttons.children().add(&button(index)); });
        let shown = buttons.children();
        Stage::new(&buttons, |place, time| place.pointer(RawPointerEventType::Move, Point::new((20 + time * 40 % 1_200) as f64, 12.0)))
            .seen(move |_, _| format!("{:?}", (0..shown.count()).position(|index| shown.get(index).is_pointer_over())))
    };
    a_hover_of_a_wall: "a hover of a wall", PAIR, Change, 1, 60, |_, size| {
        let (canvas, tiles) = wall(size);
        tiles.iter().for_each(|tile| tile.tile.classes().add("tile"));
        let fill = Setter::new(Border::background_property(), Some(brush(0xFFFFFFFF)));
        canvas.styles().add(&Style::with_setters(Selectors::of_type::<Border>().class("tile").class(":pointerover"), [fill]));
        let shown = tiles.clone();
        Stage::new(&canvas, |place, time| place.pointer(RawPointerEventType::Move, Point::new((2 + time * 6 % 900) as f64, 2.0)))
            .seen(move |_, _| format!("{:?}", shown.iter().position(|tile| tile.tile.is_pointer_over())))
    };
    a_press: "a press" ["down", "up"], &[50, 200], Change, 2, 30, |_, size| {
        let buttons = WrapPanel::new();
        (0..size).for_each(|index| { buttons.children().add(&button(index)); });
        Stage::new(&buttons, |place, time| {
            let at = Point::new((20 + time / 2 * 40 % 1_200) as f64, 12.0);
            place.pointer(RawPointerEventType::Move, at);
            place.pointer(if is_odd(time) { RawPointerEventType::LeftButtonUp } else { RawPointerEventType::LeftButtonDown }, at);
        })
    };
    a_focus: "a focus", &[20, 80], Change, 1, 60, |_, size| {
        // The tabulator goes from control to control.
        Stage::new(&form(size), |place, _| place.key(Key::Tab)).seen(|place, _| {
            let content = place.shown.window.clone().upcast::<Visual>();
            focused_place(&content, &mut 0).map_or(String::from("none"), |index| index.to_string())
        })
    };
    a_letter: "a letter", &[2_000, 8_000], Whole, 1, 60, |_, size| text_box(size, TextWrapping::Wrap, |place, _, _| place.type_text("a"));
    a_letter_of_a_line: "a letter of a line", &[100, 400], Whole, 1, 60, |_, size| {
        text_box(size, TextWrapping::NoWrap, |place, _, _| place.type_text("a"))
    };
    a_caret: "a caret", &[2_000, 8_000], Change, 1, 60, |_, size| {
        text_box(size, TextWrapping::Wrap, |place, _, _| place.key(Key::Right))
    };
    a_part_selected: "a part selected", &[2_000, 8_000], Whole, 1, 60, |_, size| {
        text_box(size, TextWrapping::Wrap, |_, input, time| {
            input.set_selection_start(100);
            input.set_selection_end(100 + (time % 60) as i32 * 10);
        })
    };
    a_letter_of_paragraphs: "a letter of paragraphs", &[20_000, 100_000], Whole, 1, 30, |_, size| {
        // Paragraphs of a hundred letters: a key may follow the one it is in, or all of them.
        let words: String = "a text of short words ".chars().cycle().take(99).chain(['\n']).collect();
        text_box_with(&words.repeat(size / 100), TextWrapping::Wrap, |place, _, _| place.type_text("a"))
    };
    a_text_of_an_inline: "a text of an inline", &[100, 1_000], Whole, 1, 60, |_, size| {
        let (paragraph, runs) = paragraph(size);
        Stage::new(&paragraph, move |_, time| runs[size / 2].set_text(Some(&format!("other{:03} ", time % 1_000))))
    };
    a_color_of_an_inline: "a color of an inline", &[100, 1_000], Whole, 1, 60, |_, size| {
        // Nothing has another place by it.
        let (paragraph, runs) = paragraph(size);
        Stage::new(&paragraph, move |_, time| runs[size / 2].set_foreground(Some(color(time))))
    };
    a_line_more: "a line more", &[200, 2_000], Whole, 1, 60, |_, size| {
        // A log that is one text.
        let lines = RefCell::new((0..size).map(|line| format!("{line}: a line of the log\n")).collect::<String>());
        let log = text(12.0, &lines.borrow());
        let shown = log.clone();
        // Its last lines are at the bottom of the window.
        let window = Canvas::new();
        Canvas::set_bottom(&log, 0.0);
        window.children().add(&log);
        Stage::new(&window, move |_, time| {
            lines.borrow_mut().push_str(&format!("{time}: a line of the log\n"));
            log.set_text(Some(&lines.borrow()));
        })
        .seen(move |_, _| shown.bounds().height.to_string())
    };

    // Styles, resources, values that go down the tree.
    a_theme: "a theme" ["dark", "light"], &[20, 80], Whole, 2, 30, |_, size| {
        Stage::new(&form(size), |place, time| {
            let variant = if is_odd(time) { ThemeVariant::light() } else { ThemeVariant::dark() };
            place.shown.window.set_requested_theme_variant(Some(variant));
        })
    };
    a_theme_of_a_wall: "a theme of a wall", LARGE_PAIR, Whole, 2, 30, |_, size| {
        // Next to nothing in the tree depends on the theme.
        Stage::new(&wall(size).0, |place, time| {
            let variant = if is_odd(time) { ThemeVariant::light() } else { ThemeVariant::dark() };
            place.shown.window.set_requested_theme_variant(Some(variant));
        })
    };
    a_used_resource: "a used resource", &[50, 200], Whole, 1, 60, |_, size| {
        // The templates of all buttons follow the resource.
        let buttons = WrapPanel::new();
        (0..size).for_each(|index| { buttons.children().add(&button(index)); });
        let resources = buttons.resources();
        Stage::new(&buttons, move |_, time| resources.set("ButtonBackground", Some(Rc::new(color(time)) as BoxedValue)))
    };
    a_style_more: "a style more" ["add", "remove"], PAIR, Whole, 2, 30, |_, size| {
        // A style comes to the styles of the content, and goes.
        let (canvas, _tiles) = wall(size);
        let width = Setter::new(Border::border_thickness_property(), Thickness::uniform(1.0));
        let style = Style::with_setters(Selectors::of_type::<Border>(), [width]);
        let styles = canvas.styles();
        Stage::new(&canvas, move |_, time| if is_odd(time) { styles.remove(&style); } else { styles.add(&style) })
    };
    a_class_above: "a class above", PAIR, Whole, 1, 60, |_, size| {
        let (canvas, _tiles) = wall(size);
        let fade = Setter::new(Visual::opacity_property(), 0.5);
        let below = Selectors::of_type::<Canvas>().class("dim").descendant().of_type::<TextBlock>();
        canvas.styles().add(&Style::with_setters(below, [fade]));
        Stage::new(&canvas.clone(), move |_, time| canvas.classes().set("dim", !is_odd(time)))
    };
    a_class_of_many: "a class of many", &[64, 256], Change, 1, 60, |_, size| {
        // As many classes that styles name; an element has one of them.
        let (canvas, boxes) = bordered_boxes(size);
        for index in 0..size {
            let fill = Setter::new(Border::border_brush_property(), Some(fresh(index)));
            canvas.styles().add(&Style::with_setters(Selectors::of_type::<Border>().class(&format!("kind-{index}")), [fill]));
        }
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| {
            let index = time * 7919 % size;
            let classes = boxes[index].classes();
            let name = format!("kind-{index}");
            classes.set(&name, !classes.contains(&name));
        })
        .seen(move |_, time| one(&shown, time).border_brush().is_some().to_string())
    };
    classes_in_combination: "classes in combination", &[4, 12], Change, 1, 240, |_, size| {
        // As many classes with a style each, which the elements have in every combination.
        let (canvas, boxes) = bordered_boxes(400);
        let names: Vec<_> = (0..size).map(|index| format!("part-{index}")).collect();
        for (index, name) in names.iter().enumerate() {
            let fill = Setter::new(Border::border_brush_property(), Some(fresh(index)));
            canvas.styles().add(&Style::with_setters(Selectors::of_type::<Border>().class(name), [fill]));
        }
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| {
            // Four elements at a time, each with another class than before.
            for number in time * 4..time * 4 + 4 {
                let classes = one(&boxes, number).classes();
                let name = &names[(number * 31 + number / boxes.len()) % names.len()];
                classes.set(name, !classes.contains(name));
            }
        })
        .seen(move |_, time| one(&shown, time * 4).classes().snapshot().iter().filter(|name| name.starts_with("part-")).count().to_string())
    };
    a_child_in_front: "a child in front", &[100, 1_000], Whole, 1, 60, |_, size| {
        // A style for every other child: with one more in front, all children are the others.
        let (canvas, boxes) = bordered_boxes(size);
        let fill = Setter::new(Border::border_brush_property(), Some(fresh(1)));
        canvas.styles().add(&Style::with_setters(Selectors::of_type::<Border>().nth_child(2, 1), [fill]));
        let children = canvas.children();
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| {
            let last = &boxes[size - 1 - time % size];
            children.remove(last);
            children.insert(0, last);
        })
        .seen(move |_, _| shown[0].border_brush().is_some().to_string())
    };
    an_inherited_value: "an inherited value", PAIR, Whole, 1, 60, |_, size| {
        let (canvas, _tiles) = wall(size);
        Stage::new(&canvas.clone(), move |_, time| TextElement::set_foreground_on(&canvas, Some(color(time))))
    };
    a_deep_inherited_value: "a deep inherited value", &[8, 32], Whole, 1, 60, |_, size| {
        // A value set above a chain in which every element has a value of its own for another property.
        let content = nest(size, &text(12.0, "deep").upcast(), |around, level| TextElement::set_font_size_on(around, 10.0 + (level % 4) as f64));
        let above = content.clone();
        Stage::new(&content, move |_, time| TextElement::set_foreground_on(&above, Some(color(time))))
    };
    a_shared_brush: "a shared brush", PAIR, Whole, 1, 60, |_, size| {
        // All boxes show one brush, whose color changes.
        let shared = SolidColorBrush::with_color(Color::from_uint32(COLORS[0]));
        let (canvas, boxes) = boxes(size);
        boxes.iter().for_each(|item| item.set_background(Some((&shared).into())));
        Stage::new(&canvas, move |_, time| shared.set_color(Color::from_uint32(COLORS[time % COLORS.len()])))
    };
    a_brush_for_each: "a brush for each", PAIR, Whole, 1, 60, |_, size| {
        // All boxes get another brush that can change.
        let (canvas, boxes) = boxes(size);
        Stage::new(&canvas, move |_, time| {
            let brush = SolidColorBrush::with_color(Color::from_uint32(COLORS[time % COLORS.len()]));
            boxes.iter().for_each(|item| item.set_background(Some((&brush).into())));
        })
    };
    a_local_value: "a local value", PAIR, Whole, 1, 60, |_, size| {
        // Every box gets a value that nothing shows.
        let (canvas, boxes) = boxes(size);
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| boxes.iter().for_each(|item| item.set_tag(Some(Rc::new(time as i32) as BoxedValue))))
            .seen(move |_, _| format!("{:?}", shown[0].tag().and_then(|tag| tag.downcast_ref::<i32>().copied())))
    };
    a_number: "a number", PAIR, Whole, 1, 60, |_, size| {
        // Every box gets another number that nothing shows: the write of a local value, and nothing beside it.
        let (canvas, boxes) = boxes(size);
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| boxes.iter().for_each(|item| ToolTip::set_show_delay(item, 400 + (time % 2) as i32)))
            .seen(move |_, _| ToolTip::get_show_delay(&shown[0]).to_string())
    };
    a_direct_number: "a direct number", PAIR, Whole, 1, 60, |_, size| {
        // As before, of a property whose value the object has itself, and which nobody listens to.
        let (canvas, _boxes) = boxes(size);
        let animations: Vec<_> = (0..size).map(|_| Animation::new()).collect();
        let shown = animations[0].clone();
        Stage::new(&canvas, move |_, time| animations.iter().for_each(|item| item.set_speed_ratio(1.0 + (time % 2) as f64)))
            .seen(move |_, _| shown.speed_ratio().to_string())
    };
    a_number_that_may_be_refused: "a number that may be refused", PAIR, Whole, 1, 60, |_, size| {
        // As before, of a property with a validation. The boxes are in no grid.
        let (canvas, boxes) = boxes(size);
        let shown = boxes.clone();
        Stage::new(&canvas, move |_, time| boxes.iter().for_each(|item| Grid::set_row(item, (time % 2) as i32)))
            .seen(move |_, _| Grid::get_row(&shown[0]).to_string())
    };

    // Layout.
    a_cell: "a cell", &[50, 200], Whole, 1, 60, |_, size| {
        // A text of a grid whose columns are as wide as their content.
        let grid = Grid::new();
        grid.set_column_definitions(ColumnDefinitions::parse("Auto,Auto,*,Auto").expect("columns"));
        grid.set_row_definitions(RowDefinitions::parse(&vec!["Auto"; size].join(",")).expect("rows"));
        let mut cells = Vec::new();
        for index in 0..size * 4 {
            let cell = text(2.0, &format!("{index}"));
            Grid::set_row(&cell, (index / 4) as i32);
            Grid::set_column(&cell, (index % 4) as i32);
            grid.children().add(&cell);
            cells.push(cell);
        }
        Stage::new(&grid, move |_, time| one(&cells, time).set_text(Some(&format!("{}", time * 977))))
    };
    a_deep_change: "a deep change", &[16, 64], Whole, 1, 60, |_, size| {
        // The text changes its size, and all boxes around it theirs.
        let name = text(12.0, "0");
        let content = nest(size, &name.clone().upcast(), |around, _| {
            around.set_horizontal_alignment(HorizontalAlignment::Left);
            around.set_vertical_alignment(VerticalAlignment::Top);
        });
        Stage::new(&content, move |_, time| name.set_text(Some(&"0".repeat(1 + time % 9))))
    };

    // The dispatcher.
    jobs: "jobs", PAIR, Whole, 1, 60, |_, size| {
        const PRIORITIES: [DispatcherPriority; 4] =
            [DispatcherPriority::NORMAL, DispatcherPriority::BACKGROUND, DispatcherPriority::INPUT, DispatcherPriority::LOADED];
        let done = Rc::new(Cell::new(0_usize));
        let shown = done.clone();
        Stage::new(&Border::new(), move |_, _| {
            for index in 0..size {
                let done = done.clone();
                Dispatcher::ui_thread().post_local(move || done.set(done.get() + 1), PRIORITIES[index % PRIORITIES.len()]);
            }
        })
        .seen(move |_, _| (shown.get() / size).to_string())
    };
    a_timer: "a timer", PAIR, Change, 1, 60, |_, size| {
        // So many timers run; one of them is started anew.
        let timers: Vec<_> = (0..size)
            .map(|index| {
                let timer = DispatcherTimer::new();
                timer.set_interval(Duration::from_secs(3_600 + index as u64));
                timer.start();
                timer
            })
            .collect();
        let timers = Timers(timers);
        Stage::new(&Border::new(), move |_, time| {
            let timer = one(&timers.0, time);
            timer.stop();
            timer.start();
        })
    };
}

/// Timers that stop when the content goes.
struct Timers(Vec<Rc<DispatcherTimer>>);

impl Drop for Timers {
    fn drop(&mut self) {
        self.0.iter().for_each(|timer| timer.stop());
    }
}

/// Windows with a text each, closed when the content goes.
struct Windows {
    shown: Vec<Shown>,
    texts: Vec<Ref<TextBlock>>,
}

impl Windows {
    fn open(place: &Rc<Place>, count: usize) -> Windows {
        let texts: Vec<_> = (0..count).map(|index| text(12.0, &format!("{index}"))).collect();
        let shown = texts.iter().map(|text| place.window(&text.clone().upcast())).collect();
        Windows { shown, texts }
    }
}

impl Drop for Windows {
    fn drop(&mut self) {
        self.shown.iter().for_each(|shown| shown.window.close());
    }
}

/// A list of `size` rows that is scrolled by `step` points a frame, and from the start again.
fn scrolled_list(size: usize, step: f64) -> Stage {
    let list = list_of(&numbers(size));
    Stage::new(&list.clone(), move |_, time| {
        let scroll = list.scroll().expect("the list is shown");
        let scroller = scroll.downcast_ref::<ScrollViewer>().expect("the scroll viewer of the list");
        scroller.set_offset(Vector::new(0.0, (time as f64 * step) % 20_000.0));
    })
}

/// A wrapped paragraph of so many inlines.
fn paragraph(count: usize) -> (Ref<TextBlock>, Vec<Ref<Run>>) {
    let paragraph = TextBlock::new();
    paragraph.set_font_size(8.0);
    paragraph.set_text_wrapping(TextWrapping::Wrap);
    let runs: Vec<_> = (0..count).map(|index| Run::with_text(Some(&format!("words{index:03} ")))).collect();
    let inlines = paragraph.inlines().expect("the inlines of the paragraph");
    runs.iter().for_each(|run| inlines.add(run));
    (paragraph, runs)
}

/// A text box with a text of so many letters, which has the focus and its caret in the middle.
fn text_box(size: usize, wrapping: TextWrapping, step: impl Fn(&Rc<Place>, &Ref<TextBox>, usize) + 'static) -> Stage {
    let words: String = "a text of short words ".chars().cycle().take(size).collect();
    text_box_with(&words, wrapping, step)
}

/// The same with a text.
fn text_box_with(text: &str, wrapping: TextWrapping, step: impl Fn(&Rc<Place>, &Ref<TextBox>, usize) + 'static) -> Stage {
    let input = TextBox::new();
    input.set_accepts_return(true);
    input.set_text(Some(text));
    let size = text.len();
    input.set_text_wrapping(wrapping);
    let is_focused = Cell::new(false);
    Stage::new(&input.clone(), move |place, time| {
        if !is_focused.replace(true) {
            input.focus();
            input.set_caret_index((size / 2) as i32);
        }
        step(place, &input, time);
    })
}
