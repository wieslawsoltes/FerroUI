//! Port of `Program.cs` of `ControlCatalog.Browser`: the browser entry point
//! of the ControlCatalog sample.
//!
//! The host page (`wwwroot/main.js`) creates the WebAssembly module, hands it
//! to the script side of the platform and calls [`run_main`] with the
//! address of the page; the application starts in the element `out` of the
//! page and the function returns, leaving the page to drive it. Build and
//! assemble the site with `scripts/build-browser.sh control-catalog-browser`
//! and serve `target/browser/control-catalog-browser` with any static web
//! server.
//!
//! The query string selects the rendering modes, in order of preference and
//! separated by `;`: `?RenderingMode=Software2D`,
//! `?RenderingMode=WebGL2;Software2D`, and whether the file dialogs use the
//! polyfill: `?PreferFileDialogPolyfill=true`.
//!
//! Addition of the port: built with threads
//! (`scripts/build-browser.sh control-catalog-browser --threads`, served
//! cross-origin isolated, or isolated by the service worker of the site) the
//! catalog is rendered by a render thread: the compositor and Skia run in a
//! worker that owns the canvas. `?RenderThread=false` keeps such a module on
//! the thread of the page. Without threads the option does nothing.
//!
//! Additions of the port: the application registers the embedded Inter font
//! and makes it the default family, because the browser has no system
//! fonts and the Skia build of the port has no default typeface. Trace
//! output goes to the standard output of the module (the console log of the
//! page), as the console trace listener of the managed original writes it.
//!
//! Addition of the port, for the behaviour tests of the site
//! (`scripts/browser/tests/control_catalog.test.mjs`): the export
//! [`catalog_state`] reports what the view shows, so that the tests can find
//! the controls they drive with real pointer and key events and check the
//! effect; [`catalog_request_frame`] and [`catalog_frame_drawn`] tell when
//! the view has drawn that state (a view is hit from what its last frame
//! drew); [`catalog_rendering`] reports which thread drew the frames;
//! [`catalog_memory`] how much of the memory of the module is in use;
//! [`catalog_scene_3d`] what drew the 3D scenes of the section "3D"; and
//! [`catalog_panic_in_frame`] makes the next frame panic.
//! The native control demo of the browser (`EmbedSampleWeb`) is in
//! [`embed_sample_browser`].
//!
//! Addition of the port: the pictures and fonts of the catalog are plain
//! files next to the module, one per asset, listed with the pages that use
//! them; the host page registers the start-up files before it calls
//! [`run_main`], and the catalog asks
//! [`page_assets_browser::BrowserPageAssets`] for the files of a page before
//! it creates the page.

#![cfg_attr(target_os = "emscripten", no_main)]

mod embed_sample_browser;
mod media_samples;
mod page_assets_browser;

use control_catalog::pages::EmbedSample;
use control_catalog::view_models::MainWindowViewModel;
use control_catalog::{App, MainView, PageAssets};
use embed_sample_browser::EmbedSampleWeb;
use page_assets_browser::BrowserPageAssets;
use ferroui_base::logging::LogEventLevel;
use ferroui_base::media::{FontFamily, FontManager, FontManagerOptions, Typeface};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::rendering::composition::transport::CompositionBatch;
use ferroui_base::rendering::composition::ElementComposition;
#[cfg(all(any(feature = "cdp", feature = "automation"), target_arch = "wasm32"))]
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Point, Ref, Visual};
use ferroui_browser::interop::canvas_helper::{
    RENDER_TARGET_KIND_SOFTWARE, RENDER_TARGET_KIND_WEB_GL, RENDER_TARGET_KIND_WEB_GPU,
};
use ferroui_browser::interop::thread_proxy;
use ferroui_browser::rendering::{BrowserSharedRenderLoop, RenderStatistics, RenderWorker};
use ferroui_browser::{BrowserPlatformOptions, BrowserRenderer, BrowserRenderingMode};
use ferroui_platform_integration::browser::{
    default_browser_platform_options, default_browser_renderer, BrowserAppBuilder, BrowserRendererExt,
};
use ferroui_controls::{
    AppBuilder, Application, Button, DataValidationErrors, Image, NavigationPage, TextBlock, TextBox, TopLevel,
};
use ferroui_fonts_inter::AppBuilderExtension;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

/// `Main(args)`: the entry point the host page calls once the module is
/// created and registered with the script side. `href` is the address of the
/// page (`args[0]` of the managed original).
#[wasm_bindgen(js_name = runMain)]
pub fn run_main(href: &str) {
    #[cfg(feature = "progpu")]
    {
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        ferroui_platform_integration::browser::register_progpu_renderer(|b| b.use_progpu());
    }

    let options = parse_args(&[href]).unwrap_or_else(default_browser_platform_options);
    let initial_theme = catalog_theme_of_uri(href);

    build_ferro_app()
        .log_to_text_writer(std::io::stdout(), LogEventLevel::Warning, &[])
        .after_setup(move |_| {
            media_samples::install();
            EmbedSample::set_implementation(Some(Rc::new(EmbedSampleWeb)));
            PageAssets::set_implementation(Some(Rc::new(BrowserPageAssets)));
            if let Some(theme) = initial_theme {
                App::select_initial_catalog_theme(theme);
            }
        })
        // The contrast of the page (#1833).
        .with_text_scaling()
        .start_browser_app("out", Some(options));

    #[cfg(all(feature = "cdp", target_arch = "wasm32"))]
    let _ = Dispatcher::ui_thread().invoke_local(|| {
        let lifetime = Application::current().and_then(|application| application.application_lifetime());
        if let Some(top_level) = lifetime
            .as_ref()
            .and_then(|lifetime| lifetime.as_single_top_level_application_lifetime())
            .and_then(|lifetime| lifetime.top_level())
        {
            CDP_BRIDGE.with(|bridge| *bridge.borrow_mut() = Some(ferroui_devtools::BrowserBridge::install(&top_level)));
        }
    });

    #[cfg(all(feature = "automation", target_arch = "wasm32"))]
    let _ = Dispatcher::ui_thread().invoke_local(|| {
        let lifetime = Application::current().and_then(|application| application.application_lifetime());
        if let Some(top_level) = lifetime
            .as_ref()
            .and_then(|lifetime| lifetime.as_single_top_level_application_lifetime())
            .and_then(|lifetime| lifetime.top_level())
        {
            control_catalog::register_automation_actions();
            AUTOMATION_BRIDGE.with(|bridge| {
                *bridge.borrow_mut() = Some(ferroui_automation::browser_bridge::BrowserAutomationBridge::install(&top_level));
            });
        }
    });
}

/// The top level of the application, once it has started.
fn top_level() -> Option<Ref<TopLevel>> {
    Application::current()?
        .application_lifetime()?
        .as_single_top_level_application_lifetime()?
        .top_level()
}

/// The state of the view as JSON, for the behaviour tests that drive the
/// page (`scripts/browser/tests`): whether the pane of the shell is open (`drawerOpen`), the header of
/// the current page, whether the navigation page of the main view is running
/// a navigation (it ignores another one until it has finished), the focused
/// element (its class, and its text when it is a text box) and every visible
/// text block, text box, button, image and QR preview with its class, its name, its text
/// (of a text block or a text box), its bounds in the coordinates of the view
/// (CSS pixels of the canvas) and whether the pointer reaches it at its
/// centre (`hit`: no other element covers it there); for a text block or a
/// text box also the family of the typeface the font manager finds for its
/// font family (`font`, `null` when it finds none), and for an image the
/// size of its source (`source`, `null` without one). Not a port.
#[wasm_bindgen(js_name = catalogState)]
pub fn catalog_state() -> String {
    let Some(top_level) = top_level() else { return "null".to_string() };
    let view = top_level.get_visual_descendants().find_map(|visual| visual.cast::<MainView>());
    let page = view
        .as_ref()
        .and_then(|view| from_markup_value::<Rc<MainWindowViewModel>>(&view.data_context()))
        .and_then(|view_model| view_model.current_page_item())
        .map(|item| item.header());
    let navigating = view
        .as_ref()
        .and_then(|view| view.get_visual_descendants().find_map(|visual| visual.cast::<NavigationPage>()))
        .is_some_and(|navigation| navigation.is_navigating());

    let focused = top_level.focus_manager().get_focused_element();
    let focus = match &focused {
        Some(element) => format!(
            "{{\"type\":{},\"text\":{}}}",
            json_string(element.get_type().name()),
            element.cast::<TextBox>().and_then(|text_box| text_box.text()).map_or("null".to_string(), |text| json_string(&text)),
        ),
        None => "null".to_string(),
    };

    let viewport = top_level.bounds();
    let mut elements = Vec::new();
    let font_manager = FontManager::current();
    let font = |family: FontFamily| {
        font_manager
            .try_get_glyph_typeface(&Typeface::new(family))
            .map_or("null".to_string(), |typeface| json_string(typeface.family_name()))
    };
    for visual in top_level.get_visual_descendants() {
        let (text, extra) = if let Some(text_block) = visual.cast::<TextBlock>() {
            (text_block.text(), format!(",\"font\":{}", font(text_block.font_family())))
        } else if let Some(text_box) = visual.cast::<TextBox>() {
            let has_error = DataValidationErrors::get_has_errors(&text_box);
            let error_texts: Vec<String> = DataValidationErrors::get_errors(&text_box)
                .unwrap_or_default()
                .iter()
                .map(|error| json_string(&ferroui_base::data::core::ValueTypes::to_display_string(Some(error))))
                .collect();
            (
                text_box.text(),
                format!(
                    ",\"font\":{},\"hasError\":{has_error},\"errors\":[{}]",
                    font(text_box.font_family()),
                    error_texts.join(",")
                ),
            )
        } else if visual.cast::<Button>().is_some()
            || matches!(visual.get_type().name(), "QrPreview" | "Viewport3D" | "ProgressRing" | "ProgressBar")
            || visual.name().as_deref() == Some("InlineErrorIcon")
        {
            (None, String::new())
        } else if let Some(image) = visual.cast::<Image>() {
            let source = image.source().map(|source| source.size());
            let source = source.map_or("null".to_string(), |size| format!("{{\"width\":{:.1},\"height\":{:.1}}}", size.width, size.height));
            (None, format!(",\"source\":{source}"))
        } else {
            continue;
        };
        let size = visual.bounds();
        if !visual.is_effectively_visible() || size.width <= 0.0 || size.height <= 0.0 {
            continue;
        }
        let Some(origin) = visual.translate_point(Point::new(0.0, 0.0), &top_level) else { continue };
        if origin.x >= viewport.width || origin.y >= viewport.height || origin.x + size.width <= 0.0 || origin.y + size.height <= 0.0 {
            continue;
        }
        // The topmost element at the centre is this one, one inside it, or one it is inside of.
        let centre = Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
        let hit = top_level.input_hit_test_with(centre, false).is_some_and(|hit| {
            let hit: &Visual = &hit;
            std::ptr::eq(hit, &*visual) || hit.is_visual_ancestor_of(&visual) || visual.is_visual_ancestor_of(hit)
        });
        elements.push(format!(
            "{{\"type\":{},\"name\":{},\"text\":{},\"hit\":{hit},\"x\":{:.1},\"y\":{:.1},\"width\":{:.1},\"height\":{:.1}{extra}}}",
            json_string(visual.get_type().name()),
            visual.name().map_or("null".to_string(), |name| json_string(&name)),
            text.map_or("null".to_string(), |text| json_string(&text)),
            origin.x,
            origin.y,
            size.width,
            size.height,
        ));
    }

    format!(
        "{{\"drawerOpen\":{},\"page\":{},\"navigating\":{navigating},\"focus\":{focus},\"elements\":[{}]}}",
        view.map_or("null".to_string(), |view| view.navigation_view().is_pane_open().to_string()),
        page.map_or("null".to_string(), |page| json_string(&page)),
        elements.join(","),
    )
}

/// Read-only media diagnostics for the native browser catalog smoke.
#[wasm_bindgen(js_name = catalogMediaState)]
pub fn catalog_media_state() -> String {
    let Some(s) = control_catalog::media_samples::smoke_snapshot() else {
        return "null".into();
    };
    let counters = s.budget.counters().snapshot();
    format!(
        "{{\"title\":{},\"status\":{},\"attached\":{},\"playing\":{},\"paused\":{},\"frame\":{},\"cameraActive\":{},\"frames\":{},\"imports\":{},\"reads\":{},\"quarantine\":{},\"previewAttempts\":{},\"previewBytes\":{},\"analysisAttempts\":{},\"analysisBytes\":{}}}",
        json_string(s.title), json_string(&s.status), s.attached, s.playing, s.paused,
        s.frame, s.camera_active, s.budget.usage().frames, counters.gpu_imports,
        s.budget.gpu_reads(), s.budget.quarantined_reads(),
        counters.preview.attempts, counters.preview.bytes, counters.analysis.attempts, counters.analysis.bytes
    )
}

/// Where the frames of the view are rendered, as a line of `name=value`
/// pairs, for the behaviour tests (the fields of `themedViewRendering` of
/// the example `themed_view` of the platform):
///
/// - `frames`: the frames drawn to the canvas so far;
/// - `frame_thread`: the thread that drew the last one, and `page_thread`:
///   the thread of the page, which makes this call (both 0 in a module
///   built without threads); `other_thread`: whether they differ;
/// - `render_thread`: the render thread of the platform, 0 without one, and
///   `on_render_thread`: whether the render loop of the page ticks there;
/// - `kind` (`webgl`, `software`, `none` before the first frame), `gl` (the
///   major version of OpenGL ES: 2 for WebGL 1, 3 for WebGL 2, 0 in
///   software) and `size` (device pixels) of the last frame;
/// - `ticks`: the ticks of the frame loop of the render thread, and
///   `proxied`: the calls those ticks made the main thread of the page
///   serve (`unknown` when they are not counted), with `last_proxied`, the
///   index of the function of the last one in the script of the module (-1
///   for none);
/// - `released`: the canvases of closed views the thread that renders has
///   released, and `panics`: the panics of the render thread;
/// - `renderer`: the render backend the application was started with
///   (`Skia` or `Vello`).
///
/// Not a port.
#[wasm_bindgen(js_name = catalogRendering)]
pub fn catalog_rendering() -> String {
    let statistics = RenderStatistics::current();
    let page_thread = thread_proxy::current_thread();
    let kind = match statistics.frame_kind {
        RENDER_TARGET_KIND_WEB_GPU => "webgpu",
        RENDER_TARGET_KIND_WEB_GL => "webgl",
        RENDER_TARGET_KIND_SOFTWARE => "software",
        _ => "none",
    };
    format!(
        "frames={};frame_thread={};page_thread={};other_thread={};render_thread={};on_render_thread={};kind={};gl={};size={}x{};ticks={};proxied={};last_proxied={};released={};panics={};renderer={}",
        statistics.frames,
        statistics.frame_thread,
        page_thread,
        statistics.frames > 0 && statistics.frame_thread != page_thread,
        RenderWorker::thread_id(),
        BrowserSharedRenderLoop::renders_on_render_thread(),
        kind,
        statistics.frame_gl_major_version,
        statistics.frame_width,
        statistics.frame_height,
        statistics.ticks,
        statistics.tick_proxied_calls.map_or_else(|| "unknown".to_string(), |calls| calls.to_string()),
        statistics.last_proxied_function,
        statistics.canvases_released,
        statistics.render_thread_panics,
        FerroLocator::current()
            .get_service::<BrowserPlatformOptions>()
            .map_or_else(default_browser_renderer, |options| options.renderer)
            .name(),
    )
}

/// What drew the 3D scenes of the pages of the section "3D" (`Viewport3D`, #608), as a line of
/// `name=value` pairs, for the behaviour tests: `gpu`, the scenes drawn on the GPU (ProGPU's
/// WebGPU 3D executor or Skia's GL executor on WebGL2); `cpu`, the scenes the CPU reference drew
/// on a GPU surface; and `not_drawn`, the scenes handed to a drawing context that cannot draw
/// them. Not a port.
#[wasm_bindgen(js_name = catalogScene3D)]
pub fn catalog_scene_3d() -> String {
    let mut gpu: u64 = 0;
    #[cfg(feature = "progpu")]
    {
        gpu += ferroui_progpu::scene3d_scenes_drawn_on_gpu();
    }
    #[cfg(feature = "skia")]
    {
        gpu += ferroui_skia::scene3d_counters().scenes_drawn_on_gpu as u64;
    }
    format!(
        "gpu={};cpu={};not_drawn={}",
        gpu,
        ferroui_render3d::scenes_drawn_on_cpu(),
        ferroui_base::rendering::scene3d::scenes_not_drawn(),
    )
}

ferroui_base::ferro_thread_local! {
    /// The batch of the commit [`catalog_request_frame`] asked for last.
    static REQUESTED_FRAME: RefCell<Option<Arc<CompositionBatch>>> = const { RefCell::new(None) };
}

/// Asks the view for a frame that shows everything the application has
/// changed so far, for the behaviour tests: the compositor of the view is
/// asked to commit, and [`catalog_frame_drawn`] tells when the frame of that
/// commit has been drawn. Returns whether the frame was asked for (`false`
/// before the view has a compositor). Not a port.
///
/// A view is hit from what its last frame drew, and [`catalog_state`] reads
/// the elements of the view as they are laid out now. The two differ from
/// the moment the application changes something until the frame with the
/// change is drawn: one animation frame of the thread that renders, which
/// with a render thread is as far away as the browser makes it (with a
/// software rasteriser, hundreds of milliseconds after a frame that was
/// expensive to present), while the thread of the page goes on taking
/// input. A test that clicks where the state says an element is waits for
/// this frame first, and reads the state again.
#[wasm_bindgen(js_name = catalogRequestFrame)]
pub fn catalog_request_frame() -> bool {
    let Some(top_level) = top_level() else { return false };
    let Some(visual) = ElementComposition::get_element_visual(&top_level) else { return false };
    let batch = visual.compositor().request_commit_async();
    REQUESTED_FRAME.with(|frame| *frame.borrow_mut() = Some(batch));
    true
}

/// Whether the frame [`catalog_request_frame`] asked for last has been
/// drawn: the thread that renders has applied the commit, drawn the view and
/// written what the view is hit from. `false` when no frame was asked for.
/// Not a port.
#[wasm_bindgen(js_name = catalogFrameDrawn)]
pub fn catalog_frame_drawn() -> bool {
    REQUESTED_FRAME.with(|frame| frame.borrow().as_ref().is_some_and(|batch| batch.rendered().is_completed()))
}

/// Whether the module unwinds on panic (`cfg!(panic = "unwind")`): the `--debug` build does, the
/// `browser` profile aborts as `release` and `dist` do (#567). Not a port.
#[wasm_bindgen(js_name = catalogUnwinds)]
pub fn catalog_unwinds() -> bool {
    cfg!(panic = "unwind")
}

/// Makes the next frame of the view panic, for the behaviour tests: a job
/// that panics is posted to the compositor of the view and runs on the
/// thread that renders, inside a frame. Returns whether the job was posted
/// (`false` before the view has a compositor). Not a port.
///
/// The render loop catches the panic and goes on with its next tick, as
/// upstream's loop does with the exception of a frame. On a render thread
/// the platform reports the panic to the page, which logs it as an error on
/// its console.
#[wasm_bindgen(js_name = catalogPanicInFrame)]
pub fn catalog_panic_in_frame() -> bool {
    let Some(top_level) = top_level() else { return false };
    let Some(visual) = ElementComposition::get_element_visual(&top_level) else { return false };
    visual.compositor().post_server_job(|_| panic!("catalogPanicInFrame: a frame panics on request"), false);
    true
}

/// The largest end of the dynamic memory [`catalog_memory`] has seen.
static MEMORY_PEAK: AtomicUsize = AtomicUsize::new(0);

/// How much of the memory of the module is in use, in bytes, as a line of
/// `name=value` pairs, for the measurement of what a site built with threads
/// needs (its memory is fixed: `FERROUI_BROWSER_THREAD_MEMORY_MB` of
/// `scripts/build-browser.sh`). Not a port.
///
/// - `top`: the end of the dynamic memory now. Everything the module uses
///   lies below it: its data, the stack of the page, and whatever the
///   allocator has taken from the system so far, in use or free again (the
///   stacks of the threads are allocations). The allocator gives nothing
///   back in the middle, so this is what the module needed so far;
/// - `peak`: the largest `top` any call of this function has seen (the host
///   page calls it ten times a second with `?MemoryReport=true`);
/// - `size`: the size of the memory: what a module built with threads was
///   linked with, or what the memory of one built without has grown to.
///
/// All 0 outside a web page.
#[wasm_bindgen(js_name = catalogMemory)]
pub fn catalog_memory() -> String {
    let (top, size) = module_memory();
    let peak = MEMORY_PEAK.fetch_max(top, Ordering::SeqCst).max(top);
    format!("top={top};peak={peak};size={size}")
}

/// The end of the dynamic memory and the size of the memory of the module.
#[cfg(target_os = "emscripten")]
fn module_memory() -> (usize, usize) {
    extern "C" {
        fn sbrk(increment: isize) -> *mut std::ffi::c_void;
        fn emscripten_get_heap_size() -> usize;
    }
    // SAFETY: `sbrk(0)` moves nothing and returns the current end of the
    // dynamic memory; `emscripten_get_heap_size` takes no argument and
    // returns the size of the memory. Neither touches memory.
    unsafe { (sbrk(0) as usize, emscripten_get_heap_size()) }
}

#[cfg(not(target_os = "emscripten"))]
fn module_memory() -> (usize, usize) {
    (0, 0)
}

/// `text` as a JSON string literal.
fn json_string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            control if (control as u32) < 0x20 => literal.push_str(&format!("\\u{:04x}", control as u32)),
            other => literal.push(other),
        }
    }
    literal.push('"');
    literal
}

/// The application builder of the catalog.
pub fn build_ferro_app() -> AppBuilder {
    App::with_theme_fonts(AppBuilder::configure::<App>())
        .with_inter_font()
        .with_data_annotations_validation()
        .with(Rc::new(FontManagerOptions {
            default_family_name: Some("fonts:Inter#Inter".to_string()),
            font_fallbacks: Some(App::font_fallbacks()),
            ..Default::default()
        }))
}

/// The query string of an absolute address: what follows the first `?`, up
/// to the fragment.
fn query_of(uri: &str) -> Option<&str> {
    let uri = uri.split('#').next().unwrap_or_default();
    // An absolute address has a scheme.
    uri.find(':')?;
    uri.split_once('?').map(|(_, query)| query)
}

/// The value of `name` in a query string (`a=1&b=2`), ignoring the case of
/// the name, with `+` and percent escapes decoded.
fn query_value(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| decode_query_component(value))
}

/// Select the initial catalog theme with `?Theme=macos` (or `material`); unavailable optional themes leave
/// the default active and report the missing build feature in the browser console.
fn catalog_theme_of_uri(uri: &str) -> Option<control_catalog::models::CatalogTheme> {
    use control_catalog::models::CatalogTheme;
    let value = query_value(query_of(uri)?, "Theme")?;
    let theme = match value.to_ascii_lowercase().as_str() {
        "winui" => CatalogTheme::WinUI,
        "macos" | "macos26" => CatalogTheme::MacOS,
        "material" => CatalogTheme::Material,
        "fluent" => CatalogTheme::Fluent,
        "simple" => CatalogTheme::Simple,
        other => {
            println!("ControlCatalog.Theme: unknown theme {other:?}");
            return None;
        }
    };
    if App::themes().contains(&theme) {
        Some(theme)
    } else {
        println!("ControlCatalog.Theme: {theme:?} needs the `{}` build feature", theme.build_feature());
        None
    }
}

/// Decodes `+` and `%XX` escapes of a query component; an invalid escape is
/// kept as it is.
fn decode_query_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => decoded.push(b' '),
            b'%' => match bytes.get(i + 1..i + 3).filter(|hex| hex.iter().all(u8::is_ascii_hexdigit)) {
                Some(hex) => {
                    decoded.push(hex.iter().fold(0, |byte, digit| byte * 16 + (*digit as char).to_digit(16).unwrap_or(0) as u8));
                    i += 2;
                }
                None => decoded.push(b'%'),
            },
            byte => decoded.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `bool.TryParse(value)`: `true` or `false` in any case, with surrounding
/// white space; `None` for anything else.
fn parse_bool(value: &str) -> Option<bool> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// `ParseArgs(args)`: the options of the platform from the query string of
/// the address in `args[0]`; `None` when an option has an invalid value.
fn parse_args(args: &[&str]) -> Option<BrowserPlatformOptions> {
    let query = args.first().and_then(|uri| query_of(uri)).filter(|query| !query.is_empty()).unwrap_or_default();

    let mut options = default_browser_platform_options();

    if let Some(prefer_dialogs_polyfill) = query_value(query, "PreferFileDialogPolyfill").and_then(|value| parse_bool(&value)) {
        options.prefer_file_dialog_polyfill = prefer_dialogs_polyfill;
    }

    if let Some(rendering_mode_pairs) = query_value(query, "RenderingMode") {
        let mut modes = Vec::new();
        for entry in rendering_mode_pairs.split(';').filter(|entry| !entry.is_empty()) {
            match BrowserRenderingMode::parse(entry) {
                Some(mode) => modes.push(mode),
                None => {
                    println!(
                        "ParseArgs of DemoBrowserPlatformOptions failed: \
                         Requested value '{entry}' was not found in BrowserRenderingMode."
                    );
                    return None;
                }
            }
        }
        options.rendering_mode = modes;
    }

    // Addition of the port: the render backend, `?Renderer=Vello` in a
    // module built with the feature `vello` (the hybrid mode for `WebGL2`,
    // the CPU mode for `Software2D`). A name that is no backend fails as an
    // unknown rendering mode does; a backend the module does not have
    // leaves Skia, and the line below says which one draws.
    if let Some(name) = query_value(query, "Renderer") {
        match BrowserRenderer::parse(&name) {
            Some(renderer) if renderer.is_available() => options.renderer = renderer,
            Some(renderer) => println!(
                "DemoBrowserPlatformOptions.Renderer: {} is not in this module (built without its backend feature)",
                renderer.name()
            ),
            None => {
                println!(
                    "ParseArgs of DemoBrowserPlatformOptions failed: \
                     Requested value '{name}' was not found in BrowserRenderer."
                );
                return None;
            }
        }
    } else if options.rendering_mode.first() == Some(&BrowserRenderingMode::WebGPU)
        && BrowserRenderer::ProGpu.is_available()
    {
        // On multi-backend sites (e.g. `--features progpu,skia`), `?RenderingMode=WebGPU`
        // without an explicit `&Renderer=` targets ProGPU rather than silently falling back
        // through Skia (which has no WebGPU surface) to Software2D.
        options.renderer = BrowserRenderer::ProGpu;
    }

    // Addition of the port: a module built with threads renders on a render
    // thread unless the page asks for one thread. A value `bool.TryParse`
    // rejects keeps the default, as for the option above.
    if let Some(render_thread) = query_value(query, "RenderThread").and_then(|value| parse_bool(&value)) {
        options.render_thread = render_thread;
    }

    println!("DemoBrowserPlatformOptions.PreferFileDialogPolyfill: {}", if options.prefer_file_dialog_polyfill { "True" } else { "False" });
    let rendering_mode: Vec<&str> = options.rendering_mode.iter().map(|mode| mode.name()).collect();
    println!("DemoBrowserPlatformOptions.RenderingMode: {}", rendering_mode.join(";"));
    println!("DemoBrowserPlatformOptions.Renderer: {}", options.renderer.name());
    Some(options)
}

/// The catalog only does something in a web page; elsewhere it builds so
/// that the workspace checks cover it.
#[cfg(not(target_os = "emscripten"))]
fn main() {
    println!("control-catalog-browser runs in a browser: build it with scripts/build-browser.sh control-catalog-browser");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_theme_query_respects_the_built_theme_inventory() {
        use control_catalog::models::CatalogTheme;
        assert_eq!(Some(CatalogTheme::WinUI), catalog_theme_of_uri("https://localhost/?Theme=winui"));
        let expected = if cfg!(feature = "macos-theme") { Some(CatalogTheme::MacOS) } else { None };
        assert_eq!(expected, catalog_theme_of_uri("https://localhost/?theme=MaCoS26#controls"));
        assert_eq!(None, catalog_theme_of_uri("https://localhost/?Theme=unknown"));
        assert_eq!(None, catalog_theme_of_uri("https://localhost/"));
    }

    // Not from upstream: the probe of the behaviour tests is an addition of the port.
    #[test]
    fn json_strings_are_escaped() {
        assert_eq!(r#""a \"b\" \\ c\nd\u0001""#, json_string("a \"b\" \\ c\nd\u{1}"));
    }

    #[test]
    fn rendering_modes_are_read_from_the_query_string_in_order() {
        let options = parse_args(&["http://localhost:8080/?RenderingMode=Software2D;WebGL2"]).unwrap();

        assert_eq!(vec![BrowserRenderingMode::Software2D, BrowserRenderingMode::WebGL2], options.rendering_mode);
    }

    #[test]
    fn the_name_of_the_option_and_of_the_mode_ignore_case() {
        let options = parse_args(&["http://localhost/index.html?renderingmode=software2d"]).unwrap();

        assert_eq!(vec![BrowserRenderingMode::Software2D], options.rendering_mode);
    }

    #[test]
    fn an_address_without_options_gives_the_default_options() {
        assert_eq!(Some(default_browser_platform_options()), parse_args(&["http://localhost/"]));
        assert_eq!(Some(default_browser_platform_options()), parse_args(&["http://localhost/?"]));
        assert_eq!(Some(default_browser_platform_options()), parse_args(&[]));
    }

    #[test]
    fn a_relative_address_is_not_read() {
        assert_eq!(Some(default_browser_platform_options()), parse_args(&["index.html?RenderingMode=Software2D"]));
    }

    #[test]
    fn the_file_dialog_polyfill_is_read_from_the_query_string() {
        assert!(parse_args(&["http://localhost/?PreferFileDialogPolyfill=True"]).unwrap().prefer_file_dialog_polyfill);
        assert!(parse_args(&["http://localhost/?preferfiledialogpolyfill=%20true%20"]).unwrap().prefer_file_dialog_polyfill);
        assert!(!parse_args(&["http://localhost/?PreferFileDialogPolyfill=false"]).unwrap().prefer_file_dialog_polyfill);
        // A value bool.TryParse rejects keeps the default.
        assert!(!parse_args(&["http://localhost/?PreferFileDialogPolyfill=yes"]).unwrap().prefer_file_dialog_polyfill);
    }

    // Not from upstream: the render thread is an addition of the port.
    #[test]
    fn the_render_thread_is_switched_off_from_the_query_string() {
        assert!(parse_args(&["http://localhost/"]).unwrap().render_thread);
        assert!(!parse_args(&["http://localhost/?RenderThread=false"]).unwrap().render_thread);
        assert!(!parse_args(&["http://localhost/?RenderingMode=WebGL2&renderthread=False"]).unwrap().render_thread);
        assert!(parse_args(&["http://localhost/?RenderThread=true"]).unwrap().render_thread);
        assert!(parse_args(&["http://localhost/?RenderThread=no"]).unwrap().render_thread);
    }

    // Not from upstream: the render backend is an option of the port.
    #[test]
    fn the_renderer_is_read_from_the_query_string() {
        let default_renderer = default_browser_renderer();
        assert_eq!(default_renderer, parse_args(&["http://localhost/"]).unwrap().renderer);
        let expected_skia = if BrowserRenderer::Skia.is_available() { BrowserRenderer::Skia } else { default_renderer };
        assert_eq!(expected_skia, parse_args(&["http://localhost/?Renderer=skia"]).unwrap().renderer);
        let expected_progpu = if BrowserRenderer::ProGpu.is_available() { BrowserRenderer::ProGpu } else { default_renderer };
        assert_eq!(expected_progpu, parse_args(&["http://localhost/?Renderer=progpu"]).unwrap().renderer);
        // A module without the backend keeps the default; one with it draws with it.
        let expected_vello = if BrowserRenderer::Vello.is_available() { BrowserRenderer::Vello } else { default_renderer };
        assert_eq!(expected_vello, parse_args(&["http://localhost/?RenderingMode=WebGL2&renderer=VELLO"]).unwrap().renderer);
        // Requesting WebGPU without an explicit Renderer selects ProGPU when available,
        // while an explicit Renderer=Skia overrides it.
        assert_eq!(expected_progpu, parse_args(&["http://localhost/?RenderingMode=WebGPU"]).unwrap().renderer);
        assert_eq!(expected_skia, parse_args(&["http://localhost/?RenderingMode=WebGPU&Renderer=Skia"]).unwrap().renderer);
        assert_eq!(None, parse_args(&["http://localhost/?Renderer=Direct2D"]));
    }

    // Not from upstream: the probes of the behaviour tests are additions of the port.
    #[test]
    fn the_probes_answer_outside_a_web_page() {
        assert_eq!("top=0;peak=0;size=0", catalog_memory());
        assert!(catalog_rendering().starts_with("frames="));
        assert!(!catalog_panic_in_frame());
        assert!(!catalog_request_frame());
        assert!(!catalog_frame_drawn());
    }

    #[test]
    fn an_unknown_mode_fails_the_parse() {
        assert_eq!(None, parse_args(&["http://localhost/?RenderingMode=WebGL2;WebGL3"]));
    }

    #[test]
    fn empty_entries_are_skipped_and_escapes_decoded() {
        let options = parse_args(&["http://localhost/?RenderingMode=%3BWebGL1%3B%3BSoftware2D;#top"]).unwrap();

        assert_eq!(vec![BrowserRenderingMode::WebGL1, BrowserRenderingMode::Software2D], options.rendering_mode);
    }
}

#[cfg(all(feature = "cdp", target_arch = "wasm32"))]
ferroui_base::ferro_thread_local! {
    static CDP_BRIDGE: RefCell<Option<ferroui_devtools::BrowserBridge>> = const { RefCell::new(None) };
}

#[cfg(all(feature = "automation", target_arch = "wasm32"))]
ferroui_base::ferro_thread_local! {
    static AUTOMATION_BRIDGE: RefCell<Option<ferroui_automation::browser_bridge::BrowserAutomationBridge>> =
        const { RefCell::new(None) };
}
