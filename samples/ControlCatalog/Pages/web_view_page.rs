//! Not from upstream: the page of the `WebView2` control. It shows a local document, passes a
//! message each way between the page and the application, and hosts the view again in another
//! airspace mode (#1750), with a flyout to draw over the page.

use crate::markup::{content_page_class, xaml_class};
#[cfg(feature = "webview")]
use ferroui_base::logging::{LogEventLevel, Logger};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::ContentPage;
#[cfg(feature = "webview")]
use ferroui_controls::{Button, Grid, TextBlock};
#[cfg(feature = "webview")]
use ferroui_controls_webview::{
    CoreWebView2InitializedEventArgs, WebMessageReceivedEventArgs, WebView2, WebViewAirspaceMode,
};
#[cfg(feature = "webview")]
use ferroui_media::MediaSubscription;
#[cfg(feature = "webview")]
use ferroui_media_controls::TexturePresenter;
#[cfg(feature = "webview")]
use std::cell::{Cell, RefCell};
#[cfg(feature = "webview")]
use std::rc::Rc;
#[cfg(feature = "webview")]
use std::time::Instant;

#[cfg(feature = "webview")]
const DOCUMENT: &str = "<!doctype html><html><head><title>FerroUI web view</title></head>\
<body style=\"font-family:sans-serif\"><h3>A document given as text</h3>\
<button id=\"send\">Send a message to the application</button><p id=\"reply\"></p><script>\
document.getElementById('send').onclick=function(){chrome.webview.postMessage('Hello from the page');};\
chrome.webview.addEventListener('message',function(e){document.getElementById('reply').textContent=e.data;});\
</script></body></html>";

#[cfg(feature = "webview")]
ferroui_base::ferro_thread_local! {
    static SMOKE_AIRSPACE: Cell<Option<WebViewAirspaceMode>> = const { Cell::new(None) };
    static SMOKE_LOG: Cell<bool> = const { Cell::new(false) };
}

/// Configures the initial airspace mode and metric logging for smoke runs (used by Android where
/// options arrive as Activity intent extras rather than process environment variables).
#[cfg(feature = "webview")]
pub fn set_webview_smoke_config(airspace: Option<&str>, log: bool) {
    let parsed = airspace.and_then(parse_airspace_mode);
    SMOKE_AIRSPACE.with(|slot| slot.set(parsed));
    SMOKE_LOG.with(|slot| slot.set(log));
}

#[cfg(not(feature = "webview"))]
pub fn set_webview_smoke_config(_airspace: Option<&str>, _log: bool) {}

#[cfg(feature = "webview")]
fn parse_airspace_mode(mode: &str) -> Option<WebViewAirspaceMode> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "gpu" | "gpusurface" | "gpu_surface" => Some(WebViewAirspaceMode::GpuSurface),
        "offscreen" => Some(WebViewAirspaceMode::Offscreen),
        "embedded" => Some(WebViewAirspaceMode::Embedded),
        _ => None,
    }
}

#[cfg(feature = "webview")]
fn log_smoke_line(line: &str) {
    println!("{line}");
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "WebView") {
        logger.log(None, line);
    }
}

#[repr(C)]
pub struct WebViewPage {
    base: ContentPage,
    #[cfg(feature = "webview")]
    frame_sub: RefCell<Option<MediaSubscription>>,
}

content_page_class!(WebViewPage);
ferro_class_info!(WebViewPage { new: WebViewPage::new });
xaml_class!(WebViewPage, "/Pages/WebViewPage.xaml");

impl WebViewPage {
    pub fn construct() -> Self {
        Self {
            base: ContentPage::construct(),
            #[cfg(feature = "webview")]
            frame_sub: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        #[cfg(feature = "webview")]
        this.initialize_webview();

        this
    }

    #[cfg(feature = "webview")]
    fn initialize_webview(self: &Ref<Self>) {
        let this = self;

        let status = this.get_control::<TextBlock>("Status");
        let view = this.get_control::<WebView2>("View");
        let initial_mode = SMOKE_AIRSPACE
            .with(Cell::get)
            .or_else(|| std::env::var("FERROUI_CATALOG_WEBVIEW_AIRSPACE").ok().as_deref().and_then(parse_airspace_mode));
        if let Some(mode) = initial_mode {
            view.set_airspace_mode(mode);
        }
        let log_webview = SMOKE_LOG.with(Cell::get)
            || std::env::var("FERROUI_CATALOG_WEBVIEW_LOG").is_ok_and(|v| v == "1");
        let started_at = Instant::now();

        let weak_status = status.downgrade();
        let weak_view = view.downgrade();
        let weak_page = this.downgrade();
        view.core_web_view2_initialized().add(Rc::new(move |args: &CoreWebView2InitializedEventArgs| {
            if let (Some(status), Some(view)) = (weak_status.upgrade(), weak_view.upgrade()) {
                let text = match &args.exception {
                    None => format!(
                        "The web engine is ready ({:?} asked, {:?} used).",
                        view.airspace_mode(),
                        view.effective_airspace_mode()
                    ),
                    Some(error) => format!("The web engine is not available: {error}"),
                };
                if log_webview {
                    log_smoke_line(&format!(
                        "WEBVIEW_INIT asked={:?} effective={:?} error={:?} elapsed_ms={:.2}",
                        view.airspace_mode(),
                        view.effective_airspace_mode(),
                        args.exception,
                        started_at.elapsed().as_secs_f64() * 1000.0
                    ));
                }
                status.set_text(Some(text.as_str()));
                if args.exception.is_none() {
                    if let Some(page) = weak_page.upgrade() {
                        page.attach_frame_metrics(&view, &status, log_webview, started_at);
                    }
                }
            }
        }));
        // A mode is used from the next attachment: the view is hosted again in it.
        let root = this.get_control::<Grid>("LayoutRoot");
        for (name, mode) in [
            ("EmbeddedButton", WebViewAirspaceMode::Embedded),
            ("GpuSurfaceButton", WebViewAirspaceMode::GpuSurface),
            ("OffscreenButton", WebViewAirspaceMode::Offscreen),
        ] {
            let weak_view = view.downgrade();
            let weak_root = root.downgrade();
            let weak_page = this.downgrade();
            this.get_control::<Button>(name).click(move |_, _| {
                let (Some(view), Some(root)) = (weak_view.upgrade(), weak_root.upgrade()) else {
                    return;
                };
                if view.airspace_mode() == mode {
                    return;
                }
                if let Some(page) = weak_page.upgrade() {
                    page.frame_sub.borrow_mut().take();
                }
                root.children().remove(&view);
                view.set_airspace_mode(mode);
                root.children().add(view.clone());
            });
        }
        let weak_status = status.downgrade();
        let weak_view = view.downgrade();
        view.web_message_received().add(Rc::new(move |args: &WebMessageReceivedEventArgs| {
            if let (Some(status), Some(message)) = (weak_status.upgrade(), args.try_get_web_message_as_string()) {
                status.set_text(Some(format!("The page says: {message}").as_str()));
            }
            if let Some(view) = weak_view.upgrade() {
                view.post_web_message_as_string("Hello from the application");
            }
        }));
        view.navigate_to_string(DOCUMENT);
    }

    #[cfg(feature = "webview")]
    fn attach_frame_metrics(
        &self,
        view: &Ref<WebView2>,
        status: &Ref<TextBlock>,
        log_webview: bool,
        started_at: Instant,
    ) {
        self.frame_sub.borrow_mut().take();
        let presenter = view
            .get_visual_descendants()
            .find_map(|child| child.cast::<TexturePresenter>());
        let Some(presenter) = presenter else {
            return;
        };
        let weak_status = status.downgrade();
        let weak_view = view.downgrade();
        let count = Rc::new(Cell::new(0u64));
        let window_start = Rc::new(Cell::new(Instant::now()));
        let window_frames = Rc::new(Cell::new(0u64));
        let last_fps = Rc::new(Cell::new(0.0f64));
        let last_frame_at = Rc::new(Cell::new(Instant::now()));
        *self.frame_sub.borrow_mut() = Some(presenter.frame_presented().subscribe(move |meta| {
            let n = count.get() + 1;
            count.set(n);
            let wf = window_frames.get() + 1;
            window_frames.set(wf);
            let delta_ms = last_frame_at.get().elapsed().as_secs_f64() * 1000.0;
            last_frame_at.set(Instant::now());
            let elapsed = window_start.get().elapsed().as_secs_f64();
            if elapsed >= 0.5 {
                last_fps.set(wf as f64 / elapsed);
                window_frames.set(0);
                window_start.set(Instant::now());
            }
            if let (Some(status), Some(view)) = (weak_status.upgrade(), weak_view.upgrade()) {
                let fps = last_fps.get();
                if log_webview && (n <= 10 || n % 30 == 0) {
                    log_smoke_line(&format!(
                        "WEBVIEW_FRAME effective={:?} {}x{} frame={} seq={} delta_ms={:.2} fps={:.1} elapsed_ms={:.2}",
                        view.effective_airspace_mode(),
                        meta.width,
                        meta.height,
                        n,
                        meta.identity.sequence,
                        delta_ms,
                        fps,
                        started_at.elapsed().as_secs_f64() * 1000.0
                    ));
                }
                let fps_text = if fps > 0.0 { format!("{fps:.1} fps") } else { "warming".to_owned() };
                status.set_text(Some(
                    format!(
                        "{:?} active ({}x{}, frame #{}, {}).",
                        view.effective_airspace_mode(),
                        meta.width,
                        meta.height,
                        n,
                        fps_text
                    )
                    .as_str(),
                ));
            }
        }));
    }
}
