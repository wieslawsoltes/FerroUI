//! Multi-window browser example exercising real separate browser windows,
//! ProGPU WebGPU / Skia / Vello rendering, `ClassicDesktopStyleApplicationLifetime`,
//! `BrowserAppState` persistence/restoration, and multi-mode `BrowserNavigationHistory`.
//!
//! Build with:
//! - ProGPU WebGPU: `scripts/build-browser.sh browser_windows --no-default-features --features progpu`
//! - Skia (default): `scripts/build-browser.sh browser_windows`
//! - Vello: `scripts/build-browser.sh browser_windows --no-default-features --features vello`

#![cfg_attr(target_os = "emscripten", no_main)]

#[cfg(target_arch = "wasm32")]
mod app {

use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, FontManagerOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, BoxedValue, FerroLocator, FerroObjectImpl, LocatorExtensions,
    PixelPoint, Ref, Size, Thickness,
};
use ferroui_browser::interop::canvas_helper::{
    RENDER_TARGET_KIND_SOFTWARE, RENDER_TARGET_KIND_WEB_GL, RENDER_TARGET_KIND_WEB_GPU,
};
use ferroui_browser::rendering::RenderStatistics;
use ferroui_browser::{
    BrowserActivatableLifetime, BrowserAppState, BrowserNavigationHistory, BrowserNavigationMode,
    BrowserNavigationOptions, BrowserPlatformOptions, BrowserRenderer, BrowserRenderingMode,
    BrowserWindowFallbackPolicy, BrowserWindowHostKind, BrowserWindowImpl,
};
use ferroui_platform_integration::browser::{BrowserAppBuilder, BrowserRendererExt};
use ferroui_controls::platform::{IWindowBaseImpl, IWindowImpl};
use ferroui_controls::{
    AppBuilder, Application, ApplicationImpl, ApplicationImplExt, Border, Button, Control, NewApplication,
    StackPanel, TextBlock, TextBox, Window, WindowResizeReason,
};
use ferroui_fonts_inter::AppBuilderExtension;
use ferroui_themes_fluent::FluentTheme;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;

struct ChildEntry {
    window: Ref<Window>,
    clicks: Rc<Cell<u32>>,
    text_box: Ref<TextBox>,
}

struct DemoState {
    lifetime_kind: String,
    main_window: Option<Ref<Window>>,
    main_clicks: Rc<Cell<u32>>,
    got_input_when_disabled: Rc<Cell<u32>>,
    children: Vec<ChildEntry>,
    history: Option<BrowserNavigationHistory>,
    nav_route: String,
    nav_state: String,
    nav_events: Vec<String>,
    pending_restore_count: usize,
    pending_restore_titles: Vec<String>,
}

impl Default for DemoState {
    fn default() -> Self {
        Self {
            lifetime_kind: "desktop".to_string(),
            main_window: None,
            main_clicks: Rc::new(Cell::new(0)),
            got_input_when_disabled: Rc::new(Cell::new(0)),
            children: Vec::new(),
            history: None,
            nav_route: "/home".to_string(),
            nav_state: String::new(),
            nav_events: Vec::new(),
            pending_restore_count: 0,
            pending_restore_titles: Vec::new(),
        }
    }
}

ferroui_base::ferro_thread_local! {
    static STATE: RefCell<DemoState> = RefCell::new(DemoState::default());
    static THEME_VARIANT: RefCell<Option<String>> = const { RefCell::new(None) };
    static NAV_MODE: RefCell<BrowserNavigationMode> = const { RefCell::new(BrowserNavigationMode::Hash) };
}

fn text_val(s: &str) -> Option<BoxedValue> {
    Some(Rc::new(s.to_string()))
}

fn host_kind_name(kind: BrowserWindowHostKind) -> &'static str {
    match kind {
        BrowserWindowHostKind::Pending => "pending",
        BrowserWindowHostKind::MainPage => "main_page",
        BrowserWindowHostKind::Popup => "popup",
        BrowserWindowHostKind::InPageOverlay => "in_page_overlay",
    }
}

fn browser_impl_of(window: &Window) -> Option<Rc<BrowserWindowImpl>> {
    let imp = window.platform_impl()?;
    let bw = imp.as_any().downcast_ref::<BrowserWindowImpl>()?;
    BrowserWindowImpl::try_get_window(bw.window_id())
}

fn build_main_content() -> Ref<Control> {
    let root = Border::new();
    root.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0x1E, 0x3A, 0x5F)))));
    root.set_padding(Thickness::uniform(16.0));

    let panel = StackPanel::new();
    panel.set_spacing(10.0);

    let title = TextBlock::new();
    title.set_text(Some("FerroUI Multi-Window Browser Demo"));
    title.set_font_size(20.0);
    title.set_foreground(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0xF5, 0xF8, 0xFF)))));

    let open_child_btn = Button::new();
    open_child_btn.set_content(text_val("Open Child Window"));
    open_child_btn.set_horizontal_alignment(HorizontalAlignment::Left);
    open_child_btn.set_width(220.0);
    open_child_btn.set_height(38.0);
    open_child_btn.click(|_, _| {
        STATE.with(|s| {
            let st = s.borrow();
            st.main_clicks.set(st.main_clicks.get() + 1);
        });
        let _ = open_child_window_internal("Popup From Click", 180, 140, 420.0, 320.0, false);
    });

    let nav_btn = Button::new();
    nav_btn.set_content(text_val("Push Route /docs/42"));
    nav_btn.set_horizontal_alignment(HorizontalAlignment::Left);
    nav_btn.set_width(220.0);
    nav_btn.set_height(38.0);
    nav_btn.click(|_, _| {
        let _ = navigate_internal("push", "/docs/42", "{\"doc\":42}");
    });

    panel.children().add(title);
    panel.children().add(open_child_btn);
    panel.children().add(nav_btn);
    root.set_child(Some(panel.upcast()));
    root.upcast()
}

fn open_child_window_internal(title: &str, x: i32, y: i32, width: f64, height: f64, modal: bool) -> i32 {
    let child = Window::new();
    child.set_title(Some(title.to_string()));
    child.set_width(width);
    child.set_height(height);
    child.set_position(PixelPoint::new(x, y));

    let clicks = Rc::new(Cell::new(0));
    let root = Border::new();
    // Bright emerald green background so automated pixel tests unambiguously detect live rendering.
    root.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0x1F, 0x9D, 0x55)))));
    root.set_padding(Thickness::uniform(16.0));

    let panel = StackPanel::new();
    panel.set_spacing(12.0);

    let heading = TextBlock::new();
    heading.set_text(Some(title));
    heading.set_font_size(18.0);
    heading.set_foreground(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0xFF, 0xFF, 0xFF)))));

    let btn = Button::new();
    btn.set_content(text_val("Child Action"));
    btn.set_horizontal_alignment(HorizontalAlignment::Left);
    btn.set_width(200.0);
    btn.set_height(44.0);
    btn.click({
        let clicks = clicks.clone();
        move |_, _| clicks.set(clicks.get() + 1)
    });

    let text_box = TextBox::new();
    text_box.set_text(Some("init"));
    text_box.set_width(240.0);
    text_box.set_height(36.0);
    text_box.set_horizontal_alignment(HorizontalAlignment::Left);

    panel.children().add(heading);
    panel.children().add(btn);
    panel.children().add(text_box.clone());
    root.set_child(Some(panel.upcast()));
    let root_ctrl: Ref<Control> = root.upcast();
    child.set_content(Some(Rc::new(root_ctrl)));

    if let Some(bw) = browser_impl_of(&child) {
        bw.set_window_key(format!("child-{}", bw.window_id()));
        let current_route = STATE.with(|s| s.borrow().nav_route.clone());
        bw.set_route(Some(current_route));
        bw.resize(Size::new(width, height), WindowResizeReason::Application);
        bw.move_(PixelPoint::new(x, y));
    }

    if modal {
        let main_win = STATE.with(|s| s.borrow().main_window.clone());
        if let Some(main_win) = main_win {
            if let Some(main_bw) = browser_impl_of(&main_win) {
                let counter = STATE.with(|s| s.borrow().got_input_when_disabled.clone());
                main_bw.set_got_input_when_disabled(Some(Rc::new(move || {
                    counter.set(counter.get() + 1);
                })));
                main_bw.set_enabled(false);
            }
            if let Some(child_bw) = browser_impl_of(&child) {
                child_bw.set_parent(main_win.platform_impl());
                child_bw.show(true, true);
            } else {
                child.show();
            }
        } else {
            child.show();
        }
    } else {
        child.show();
    }

    let id = browser_impl_of(&child).map_or(-1, |bw| bw.window_id());
    STATE.with(|s| {
        s.borrow_mut().children.push(ChildEntry {
            window: child,
            clicks,
            text_box,
        });
    });
    id
}

fn init_navigation() {
    let mode = NAV_MODE.with(|m| m.borrow().clone());
    let initial = BrowserNavigationHistory::initial_route_from_location(&mode).unwrap_or_else(|| "/home".to_string());
    let opts = BrowserNavigationOptions { mode, initial_state: None };
    let history = BrowserNavigationHistory::with_options(&initial, opts, |ev| {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.nav_route = ev.route.clone();
            st.nav_state = ev.state.clone().unwrap_or_default();
            st.nav_events.push(format!("{}:{}:{}", ev.route, ev.delta, ev.state.as_deref().unwrap_or("")));
        });
    });
    if let Ok(history) = history {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.nav_route = initial;
            st.history = Some(history);
        });
    }
}

fn navigate_internal(action: &str, route: &str, state: &str) -> String {
    let state_opt = if state.is_empty() { None } else { Some(state) };
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let Some(ref history) = st.history else {
            return "no_history".to_string();
        };
        let res = match action {
            "push" => {
                let r = history.push_with_state(route, state_opt);
                if r.is_ok() {
                    st.nav_route = route.to_string();
                    st.nav_state = state.to_string();
                }
                r
            }
            "replace" => {
                let r = history.replace_with_state(route, state_opt);
                if r.is_ok() {
                    st.nav_route = route.to_string();
                    st.nav_state = state.to_string();
                }
                r
            }
            "back" => {
                history.go_back();
                Ok(())
            }
            "forward" => {
                history.go_forward();
                Ok(())
            }
            _ => return format!("unknown:{action}"),
        };
        match res {
            Ok(()) => "ok".to_string(),
            Err(err) => format!("err:{err:?}"),
        }
    })
}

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

impl ApplicationImpl for App {
    fn initialize(this: &Self) {
        Self::parent_initialize(this);
        this.set_name(Some("FerroUI Browser Multi-Window".to_string()));
        match THEME_VARIANT.with(|v| v.borrow().clone()).as_deref() {
            Some("dark") => this.set_requested_theme_variant(Some(ThemeVariant::dark())),
            Some("light") => this.set_requested_theme_variant(Some(ThemeVariant::light())),
            _ => {}
        }
        this.styles().add(FluentTheme::new().as_style());
    }

    fn on_framework_initialization_completed(this: &Self) {
        if let Some(app_state) = BrowserAppState::current() {
            let pending = app_state.pending_window_snapshots();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.pending_restore_count = pending.len();
                st.pending_restore_titles = pending.into_iter().map(|snap| snap.title).collect();
            });
        }

        let lifetime = this.application_lifetime();
        if let Some(desktop) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()) {
            let main_win = Window::new();
            main_win.set_title(Some("FerroUI Main Window".to_string()));
            main_win.set_content(Some(Rc::new(build_main_content())));
            if let Some(bw) = browser_impl_of(&main_win) {
                bw.set_window_key("main");
            }
            desktop.set_main_window(Some(main_win.clone()));
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.lifetime_kind = "desktop".to_string();
                st.main_window = Some(main_win);
            });
        } else if let Some(single) = lifetime.as_ref().and_then(|l| l.as_single_view_application_lifetime()) {
            single.set_main_view(Some(build_main_content()));
            STATE.with(|s| {
                s.borrow_mut().lifetime_kind = "singleview".to_string();
            });
        }

        init_navigation();
        Self::parent_on_framework_initialization_completed(this);
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[wasm_bindgen(js_name = bwState)]
pub fn bw_state() -> String {
    let stats = RenderStatistics::current();
    let frame_kind = match stats.frame_kind {
        RENDER_TARGET_KIND_WEB_GPU => "webgpu",
        RENDER_TARGET_KIND_WEB_GL => "webgl",
        RENDER_TARGET_KIND_SOFTWARE => "software",
        _ => "none",
    };
    let renderer = FerroLocator::current()
        .get_service::<BrowserPlatformOptions>()
        .map_or(BrowserRenderer::Skia, |o| o.renderer)
        .name();
    let (foreground, visible_windows) = FerroLocator::current()
        .get_service::<BrowserActivatableLifetime>()
        .map_or((true, 0), |a| (a.is_foreground(), a.visible_window_count()));

    STATE.with(|s| {
        let st = s.borrow();
        let main_host = st
            .main_window
            .as_ref()
            .and_then(|w| browser_impl_of(w))
            .map_or("none", |bw| host_kind_name(bw.host_kind()));

        let mut children_json = String::from("[");
        for (i, entry) in st.children.iter().enumerate() {
            if i > 0 {
                children_json.push(',');
            }
            let (id, host, open, w, h, x, y) = browser_impl_of(&entry.window).map_or(
                (-1, "none", false, 0.0, 0.0, 0, 0),
                |bw| {
                    let sz = ferroui_controls::platform::ITopLevelImpl::client_size(bw.as_ref());
                    let pos = bw.position();
                    (bw.window_id(), host_kind_name(bw.host_kind()), bw.is_popup_open(), sz.width, sz.height, pos.x, pos.y)
                },
            );
            let txt = entry.text_box.text().unwrap_or_default();
            children_json.push_str(&format!(
                "{{\"id\":{},\"host\":\"{}\",\"popup_open\":{},\"clicks\":{},\"text\":\"{}\",\"x\":{},\"y\":{},\"w\":{},\"h\":{}}}",
                id,
                host,
                open,
                entry.clicks.get(),
                json_escape(&txt),
                x,
                y,
                w.round() as i32,
                h.round() as i32,
            ));
        }
        children_json.push(']');

        let (nav_pos, can_back, can_fwd) = st.history.as_ref().map_or((0, false, false), |h| {
            (h.position(), h.can_go_back(), h.can_go_forward())
        });

        let restore_titles = st
            .pending_restore_titles
            .iter()
            .map(|t| format!("\"{}\"", json_escape(t)))
            .collect::<Vec<_>>()
            .join(",");

        let nav_events = st
            .nav_events
            .iter()
            .map(|e| format!("\"{}\"", json_escape(e)))
            .collect::<Vec<_>>()
            .join(",");

        format!(
            "{{\"lifetime\":\"{}\",\"renderer\":\"{}\",\"frame_kind\":\"{}\",\"frames\":{},\"main_host\":\"{}\",\"main_clicks\":{},\"got_input_when_disabled\":{},\"children\":{},\"nav_route\":\"{}\",\"nav_state\":\"{}\",\"nav_pos\":{},\"can_back\":{},\"can_fwd\":{},\"nav_events\":[{}],\"foreground\":{},\"visible_windows\":{},\"pending_restore_count\":{},\"pending_restore_titles\":[{}]}}",
            json_escape(&st.lifetime_kind),
            renderer,
            frame_kind,
            stats.frames,
            main_host,
            st.main_clicks.get(),
            st.got_input_when_disabled.get(),
            children_json,
            json_escape(&st.nav_route),
            json_escape(&st.nav_state),
            nav_pos,
            can_back,
            can_fwd,
            nav_events,
            foreground,
            visible_windows,
            st.pending_restore_count,
            restore_titles,
        )
    })
}

#[wasm_bindgen(js_name = bwOpenChild)]
pub fn bw_open_child(title: &str, x: i32, y: i32, w: f64, h: f64) -> i32 {
    open_child_window_internal(title, x, y, w, h, false)
}

#[wasm_bindgen(js_name = bwOpenModal)]
pub fn bw_open_modal(title: &str) -> i32 {
    open_child_window_internal(title, 220, 180, 380.0, 260.0, true)
}

#[wasm_bindgen(js_name = bwCloseChild)]
pub fn bw_close_child(index: usize) -> bool {
    let entry = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if index < st.children.len() {
            Some(st.children.remove(index))
        } else {
            None
        }
    });
    if let Some(entry) = entry {
        if let Some(main_win) = STATE.with(|s| s.borrow().main_window.clone()) {
            if let Some(main_bw) = browser_impl_of(&main_win) {
                main_bw.set_enabled(true);
            }
        }
        entry.window.close();
        return true;
    }
    false
}

#[wasm_bindgen(js_name = bwMoveResizeChild)]
pub fn bw_move_resize_child(index: usize, x: i32, y: i32, w: f64, h: f64) -> bool {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(entry) = st.children.get(index) else { return false; };
        let Some(bw) = browser_impl_of(&entry.window) else { return false; };
        bw.move_(PixelPoint::new(x, y));
        bw.resize(Size::new(w, h), WindowResizeReason::Application);
        true
    })
}

#[wasm_bindgen(js_name = bwPromoteOverlay)]
pub fn bw_promote_overlay(index: usize) -> bool {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(entry) = st.children.get(index) else { return false; };
        let Some(bw) = browser_impl_of(&entry.window) else { return false; };
        bw.promote_to_browser_window()
    })
}

#[wasm_bindgen(js_name = bwSaveState)]
pub fn bw_save_state(custom_value: &str) -> bool {
    let Some(app_state) = BrowserAppState::current() else { return false; };
    let ok1 = app_state.save_session("demo_custom", custom_value);
    let saved_windows = app_state.save_open_windows_snapshot();
    ok1 && saved_windows >= 1
}

#[wasm_bindgen(js_name = bwLoadCustomState)]
pub fn bw_load_custom_state() -> String {
    BrowserAppState::current()
        .and_then(|s| s.load_session("demo_custom"))
        .unwrap_or_default()
}

#[wasm_bindgen(js_name = bwNavigate)]
pub fn bw_navigate(action: &str, route: &str, state: &str) -> String {
    navigate_internal(action, route, state)
}

fn query_value(query: &str, name: &str) -> Option<String> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.to_string())
}

fn parse_options(query: &str) -> BrowserPlatformOptions {
    let mut options = BrowserPlatformOptions::default();
    if let Some(modes_str) = query_value(query, "RenderingMode") {
        let modes: Vec<BrowserRenderingMode> = modes_str
            .split(|c| c == ';' || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(BrowserRenderingMode::parse)
            .collect();
        if !modes.is_empty() {
            options.rendering_mode = modes;
        }
    }
    if let Some(renderer) = query_value(query, "Renderer").as_deref().and_then(BrowserRenderer::parse) {
        if renderer.is_available() && (renderer != BrowserRenderer::ProGpu || cfg!(feature = "progpu")) {
            options.renderer = renderer;
        }
    }
    if let Some(fallback) = query_value(query, "Fallback") {
        if fallback.eq_ignore_ascii_case("cancel") {
            options.browser_window_fallback = BrowserWindowFallbackPolicy::Cancel;
        }
    }
    if query_value(query, "RenderThread").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
        options.render_thread = false;
    }
    options
}

#[wasm_bindgen(js_name = runMain)]
pub fn run_main(query: &str) {
    #[cfg(feature = "progpu")]
    {
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        ferroui_platform_integration::browser::register_progpu_renderer(|builder| builder.use_progpu());
    }

    let options = parse_options(query);
    THEME_VARIANT.with(|v| *v.borrow_mut() = query_value(query, "ThemeVariant"));
    let nav_mode = match query_value(query, "NavMode").as_deref() {
        Some(m) if m.eq_ignore_ascii_case("state") => BrowserNavigationMode::StateOnly,
        Some(m) if m.eq_ignore_ascii_case("path") => BrowserNavigationMode::Path { base_path: String::new() },
        _ => BrowserNavigationMode::Hash,
    };
    NAV_MODE.with(|m| *m.borrow_mut() = nav_mode);

    let single_view = query_value(query, "Lifetime")
        .is_some_and(|v| v.eq_ignore_ascii_case("singleview"));

    let builder = AppBuilder::configure::<App>()
        .with_inter_font()
        .with(Rc::new(FontManagerOptions {
            default_family_name: Some("fonts:Inter#Inter".to_string()),
            ..Default::default()
        }));

    if single_view {
        builder.start_browser_app("out", Some(options));
    } else {
        builder.start_browser_app_with_classic_desktop_lifetime("out", &[], Some(options));
    }
}

} // mod app

#[cfg(not(target_os = "emscripten"))]
fn main() {
    println!("browser_windows runs in a browser: build it with scripts/build-browser.sh browser_windows");
}
