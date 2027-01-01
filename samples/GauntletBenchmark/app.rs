//! The application: the launch options the harness passes, the light Fluent theme, Roboto from
//! `PERF_FONTS` (or the embedded Material theme fallback on browser/mobile), and the window or
//! single-view / activity host across desktop, browser, iOS, and Android.

use crate::canvas::{CanvasBenchView, CanvasScenario};
use crate::gauntlet::GauntletView;
use crate::patchwork::PatchworkView;
use crate::wall::WallView;
use ferroui_base::media::fonts::{FontCollectionBase, FontCollectionBaseImpl};
use ferroui_base::media::FontManager;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::UriRef;
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::{Application, ApplicationImpl, ApplicationImplExt, Border, Control, NewApplication, Window};
use ferroui_themes_fluent::FluentTheme;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

const EMBEDDED_ROBOTO_REGULAR: &[u8] = include_bytes!("../../src/FerroUI.Themes.Material/Assets/Roboto-Regular.ttf");
const EMBEDDED_ROBOTO_BOLD: &[u8] = include_bytes!("../../src/FerroUI.Themes.Material/Assets/Roboto-Bold.ttf");
const EMBEDDED_MONO_FALLBACK: &[u8] = include_bytes!("../EditorDemo.Browser/Assets/NotoMono-Regular.ttf");

/// What the launch asked of the gauntlet.
#[derive(Clone, Debug)]
pub struct Launch {
    /// Load tier, 1 to 16 (the still wall and the patchwork: 1 to 20).
    pub tier: i32,
    /// Stop on this frame and hold still, for picture comparisons; 0 runs on.
    pub freeze: i32,
    /// Whether the screen is the still wall in place of the gauntlet.
    pub wall: bool,
    /// Whether the screen is the patchwork in place of the gauntlet and the still wall.
    pub patchwork: bool,
    /// Optional direct 2D Canvas (`DrawingContext`) benchmark scenario.
    pub canvas: Option<CanvasScenario>,
}

impl Default for Launch {
    fn default() -> Self {
        Self { tier: 5, freeze: 0, wall: false, patchwork: false, canvas: None }
    }
}

type LogSink = Box<dyn Fn(&str) + Send + Sync>;

static LAUNCH: OnceLock<Launch> = OnceLock::new();
static LAUNCH_SOURCE: OnceLock<fn() -> Option<Launch>> = OnceLock::new();
static LOG_SINK: OnceLock<LogSink> = OnceLock::new();
static BACKEND_LABEL: RwLock<Option<String>> = RwLock::new(None);
static REPORT_FPS: OnceLock<bool> = OnceLock::new();

impl Launch {
    /// Builds a [`Launch`] from a scenario name (`"gauntlet"`, `"wall"`, `"patchwork"`, or
    /// `"canvas_rects"` / `"canvas_shapes"` / `"canvas_paths"` / `"canvas_gradients"` /
    /// `"canvas_text"` / `"canvas_rich"`), tier, and freeze frame.
    pub fn from_scenario(scenario: &str, tier: i32, freeze: i32) -> Self {
        let scenario = scenario.trim().to_ascii_lowercase();
        let canvas = CanvasScenario::parse(&scenario);
        Self {
            tier: tier.max(1),
            freeze: freeze.max(0),
            wall: canvas.is_none() && scenario == "wall",
            patchwork: canvas.is_none() && scenario == "patchwork",
            canvas,
        }
    }

    /// Sets the options, once, before the application starts.
    pub fn set(launch: Launch) {
        if LAUNCH.set(launch).is_err() {
            panic!("the launch options are set once");
        }
    }

    /// Registers a deferred launch-options provider (used on Android where activity intent extras
    /// are only readable once the main activity resumes).
    pub fn launch_from(source: fn() -> Option<Launch>) {
        let _ = LAUNCH_SOURCE.set(source);
    }

    /// Sends `PERF` lines to `sink` instead of stdout (e.g. Android logcat or browser console)
    /// and enables per-second `PERF fps` reporting.
    pub fn report_to(sink: impl Fn(&str) + Send + Sync + 'static) {
        let _ = LOG_SINK.set(Box::new(sink));
        let _ = REPORT_FPS.set(true);
    }

    /// Records the human-readable backend label reported in `PERF_RESULT` JSON.
    pub fn set_backend_label(label: impl Into<String>) {
        if let Ok(mut guard) = BACKEND_LABEL.write() {
            *guard = Some(label.into());
        }
    }

    /// Returns the configured backend label, if any.
    pub fn backend_label() -> Option<String> {
        BACKEND_LABEL.read().ok().and_then(|guard| guard.clone())
    }

    /// Whether per-second `PERF fps N` reporting is active.
    pub fn reports_frame_rate() -> bool {
        REPORT_FPS.get().copied().unwrap_or(false)
            || LOG_SINK.get().is_some()
            || std::env::var_os("PERF_REPORT").is_some()
    }

    /// The options of this launch: the defaults when none were set.
    pub fn get() -> &'static Launch {
        LAUNCH.get_or_init(Launch::default)
    }

    /// Resolves launch options, polling the deferred host provider if present.
    fn try_resolve() -> Option<&'static Launch> {
        if let Some(launch) = LAUNCH.get() {
            return Some(launch);
        }
        if let Some(source) = LAUNCH_SOURCE.get() {
            let launch = source()?;
            let _ = LAUNCH.set(launch);
            return LAUNCH.get();
        }
        Some(Self::get())
    }

    /// The name of the screen asked for, as the harness names its scenarios.
    pub fn scenario(&self) -> &'static str {
        if let Some(canvas) = self.canvas {
            canvas.name()
        } else if self.patchwork {
            "patchwork"
        } else if self.wall {
            "wall"
        } else {
            "gauntlet"
        }
    }

    /// The screen asked for.
    pub fn screen() -> Ref<Control> {
        let launch = Self::get();
        if let Some(canvas) = launch.canvas {
            CanvasBenchView::new(canvas, launch.tier, launch.freeze).upcast()
        } else if launch.patchwork {
            PatchworkView::new(launch.tier, launch.freeze).upcast()
        } else if launch.wall {
            WallView::new(launch.tier, launch.freeze).upcast()
        } else {
            GauntletView::new(launch.tier, launch.freeze).upcast()
        }
    }

    /// Writes a `PERF` line where the harness reads it (custom sink if set, otherwise stdout).
    pub fn log(line: &str) {
        match LOG_SINK.get() {
            Some(sink) => sink(line),
            None => println!("{line}"),
        }
    }

    /// Reads a font file from `PERF_FONTS` (or `fonts/`), falling back to embedded repo fonts when
    /// running standalone or on mobile/browser. Returns `(bytes, used_embedded_fallback)`.
    pub fn read_font_with_fallback(file: &str) -> (Vec<u8>, bool) {
        #[cfg(not(target_os = "emscripten"))]
        {
            let folder = std::env::var_os("PERF_FONTS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("fonts"));
            let path = folder.join(file);
            if let Ok(bytes) = std::fs::read(&path) {
                return (bytes, false);
            }
        }
        match file {
            "Roboto-Regular.ttf" => (EMBEDDED_ROBOTO_REGULAR.to_vec(), true),
            "Roboto-Bold.ttf" => (EMBEDDED_ROBOTO_BOLD.to_vec(), true),
            "DejaVuSansMono.ttf" => (EMBEDDED_MONO_FALLBACK.to_vec(), true),
            _ => panic!("cannot read font {file} (set PERF_FONTS)"),
        }
    }

    /// The bytes of a font file (Roboto, or the monospaced face of the patchwork's chat).
    pub fn read_font(file: &str) -> Vec<u8> {
        Self::read_font_with_fallback(file).0
    }
}

/// The window every desktop app opens for the gauntlet, in logical points.
const DESKTOP_WIDTH: f64 = 1280.0;
const DESKTOP_HEIGHT: f64 = 820.0;

#[repr(C)]
pub struct App {
    base: Application,
}

ferro_class!(App: Application);
ferro_impl_classes!(App: FerroObjectImpl);

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        instantiate(Self { base: Application::construct() })
    }
}

#[ferroui_base::ferro_override]
impl ApplicationImpl for App {
    fn initialize(this: &Self) {
        Self::parent_initialize(this);
        this.set_requested_theme_variant(Some(ThemeVariant::light()));
        this.styles().add(FluentTheme::new().as_style());
        FontManager::current().add_font_collection(Rc::new(DeviceRoboto::new()));
    }

    fn on_framework_initialization_completed(this: &Self) {
        let lifetime = this.application_lifetime();
        if let Some(desktop) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()) {
            let window = Window::new();
            let launch = Launch::get();
            let title = if launch.patchwork {
                "Patchwork"
            } else if launch.wall {
                "Still wall"
            } else {
                "Gauntlet"
            };
            window.set_title(Some(title.to_string()));
            window.set_width(DESKTOP_WIDTH);
            window.set_height(DESKTOP_HEIGHT);
            window.set_can_resize(false);
            window.set_content(Some(Control::boxed(&stage())));
            desktop.set_main_window(Some(window));
        } else if let Some(activity) = lifetime.as_ref().and_then(|l| l.as_activity_application_lifetime()) {
            activity.set_main_view_factory(Some(Rc::new(|| -> Ref<Control> { stage().upcast() })));
        } else if let Some(single_view) = lifetime.as_ref().and_then(|l| l.as_single_view_application_lifetime()) {
            single_view.set_main_view(Some(stage().upcast()));
        }
        Self::parent_on_framework_initialization_completed(this);
    }
}

const LAUNCH_POLL: Duration = Duration::from_millis(4);

fn stage() -> Ref<Border> {
    let stage = Border::new();
    if !mount_screen(&stage) {
        let stage = stage.clone();
        let _timer = DispatcherTimer::run(move || !mount_screen(&stage), LAUNCH_POLL, DispatcherPriority::NORMAL).detach();
    }
    stage
}

fn mount_screen(stage: &Ref<Border>) -> bool {
    let Some(launch) = Launch::try_resolve() else {
        return false;
    };
    let backend = Launch::backend_label().unwrap_or_else(|| "default".to_string());
    Launch::log(&format!(
        "PERF scenario {} tier={} freeze={} backend={backend}",
        launch.scenario(),
        launch.tier,
        launch.freeze
    ));
    stage.set_child(&Launch::screen());
    true
}

/// Roboto from the files the other apps load (or embedded fallback), as [`Launch::read_font`] reads them.
pub struct DeviceRoboto {
    base: FontCollectionBase,
    key: url::Url,
}

impl DeviceRoboto {
    /// The family the screens name: Roboto in this collection.
    pub const FAMILY: &'static str = "fonts:Device#Roboto";

    pub fn new() -> Self {
        let collection = Self {
            base: FontCollectionBase::new(),
            key: UriRef::parse_absolute("fonts:Device").expect("the key of the collection"),
        };
        for file in ["Roboto-Regular.ttf", "Roboto-Bold.ttf"] {
            let mut stream = std::io::Cursor::new(Launch::read_font(file));
            FontCollectionBase::try_add_glyph_typeface_from_stream(&collection, &mut stream);
        }
        collection
    }
}

impl FontCollectionBaseImpl for DeviceRoboto {
    fn base(this: &Self) -> &FontCollectionBase {
        &this.base
    }

    fn key(this: &Self) -> url::Url {
        this.key.clone()
    }
}
