//! What the web view does on each platform: an honest status matrix of the features of
//! NativeWebView, as built into this crate (`WebViewDiagnostics::platform_status`), and the
//! capabilities of a running engine (`WebView2::capabilities`).

/// How far a feature is implemented on a platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebViewFeatureState {
    /// Implemented by the engine of the platform (validation is recorded separately).
    Implemented,
    /// Implemented in part; the note says what is missing.
    Partial,
    /// Not implemented on this platform; the control reports it rather than pretending.
    NotImplemented,
    /// The platform has no such feature.
    NotApplicable,
}

/// A row of the status matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebViewFeatureStatus {
    pub feature: &'static str,
    pub state: WebViewFeatureState,
    pub note: &'static str,
}

/// The platforms of the matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebViewPlatform {
    Windows,
    MacOS,
    IOS,
    Linux,
    Android,
    Browser,
}

use WebViewFeatureState::{Implemented, NotApplicable, NotImplemented, Partial};

const fn row(
    feature: &'static str,
    state: WebViewFeatureState,
    note: &'static str,
) -> WebViewFeatureStatus {
    WebViewFeatureStatus {
        feature,
        state,
        note,
    }
}

/// The status of the features on the platforms.
pub struct WebViewDiagnostics;

impl WebViewDiagnostics {
    /// The platform this build runs on.
    pub fn current_platform() -> Option<WebViewPlatform> {
        if cfg!(target_os = "windows") {
            Some(WebViewPlatform::Windows)
        } else if cfg!(target_os = "macos") {
            Some(WebViewPlatform::MacOS)
        } else if cfg!(target_os = "ios") {
            Some(WebViewPlatform::IOS)
        } else if cfg!(target_os = "android") {
            Some(WebViewPlatform::Android)
        } else if cfg!(target_os = "linux") {
            Some(WebViewPlatform::Linux)
        } else if cfg!(any(target_arch = "wasm32", target_os = "emscripten")) {
            Some(WebViewPlatform::Browser)
        } else {
            None
        }
    }

    /// The status matrix of a platform: the control and its messaging, the cross-platform layer
    /// (cancellation reports, re-hosting, the dialog and the broker), and what each engine does
    /// for the airspace modes, snapshots, status text, proxies, new-window requests and the
    /// sign-in session of the system. `Implemented` means written against the platform's API;
    /// runs on each platform are recorded with the validation of #555.
    pub fn platform_status(platform: WebViewPlatform) -> Vec<WebViewFeatureStatus> {
        let common = [
            row(
                "control and navigation",
                Implemented,
                "Source, NavigateToString, history, Reload, Stop",
            ),
            row(
                "scripts and web messages",
                Implemented,
                "ExecuteScriptAsync, window.chrome.webview both ways",
            ),
            row(
                "navigation cancellation reports",
                Implemented,
                "a canceled navigation completes with OperationCanceled at once",
            ),
            row(
                "state across re-hosting",
                Implemented,
                "a new engine shows the last document again",
            ),
            row(
                "airspace: Embedded",
                Implemented,
                "the native view is a child of the window",
            ),
        ];
        let specific: &[WebViewFeatureStatus] = match platform {
            WebViewPlatform::Windows => &[
                row(
                    "web dialog and authentication broker",
                    Implemented,
                    "a FerroUI window with a web view",
                ),
                row(
                    "system sign-in session",
                    NotImplemented,
                    "authenticate_with_system_session_async uses the web dialog",
                ),
                row(
                    "airspace: GpuSurface",
                    Partial,
                    "a composition controller renders into a visual that Windows.Graphics.Capture \
                     captures into D3D11 textures shared by NT handles, shown in FerroUI's scene \
                     on Direct2D, Vello and ProGPU (#1752); without the capture of visuals, a \
                     DirectComposition visual of the host window",
                ),
                row(
                    "airspace: Offscreen",
                    Partial,
                    "the same capture into FerroUI's scene; without it, falls back to Embedded",
                ),
                row("snapshots", Implemented, "CapturePreview as PNG"),
                row(
                    "status text",
                    Implemented,
                    "StatusBarTextChanged of ICoreWebView2_12 (runtime 1.0.1185 and later)",
                ),
                row(
                    "per-instance proxy",
                    Implemented,
                    "--proxy-server in the environment options, with a profile folder per proxy",
                ),
                row(
                    "new-window requests",
                    Implemented,
                    "NewWindowRequested, handled: WebView2 opens no window of its own",
                ),
            ],
            WebViewPlatform::MacOS => &[
                row(
                    "web dialog and authentication broker",
                    Implemented,
                    "a FerroUI window with a web view",
                ),
                row(
                    "system sign-in session",
                    Implemented,
                    "ASWebAuthenticationSession; an https callback needs macOS 14.4",
                ),
                row(
                    "airspace: GpuSurface",
                    NotImplemented,
                    "falls back to Embedded: WKWebView's layer is composed by Core Animation above \
                     the FerroUI layer, and the window's layer tree has no slot for a layer under \
                     FerroUI content yet",
                ),
                row(
                    "airspace: Offscreen",
                    NotImplemented,
                    "falls back to Embedded; a CPU copy of the frames is not used",
                ),
                row("snapshots", Implemented, "takeSnapshotWithConfiguration as PNG"),
                row(
                    "status text",
                    Partial,
                    "the link under the pointer, reported by a script: WKWebView reports no \
                     status text",
                ),
                row(
                    "per-instance proxy",
                    Implemented,
                    "proxyConfigurations of a data store per identifier (macOS 14 and later; \
                     ignored before)",
                ),
                row("new-window requests", Implemented, "WKUIDelegate createWebView"),
            ],
            WebViewPlatform::IOS => &[
                row(
                    "web dialog and authentication broker",
                    Partial,
                    "the broker runs in a web view; the system session is the better choice",
                ),
                row(
                    "system sign-in session",
                    Implemented,
                    "ASWebAuthenticationSession; an https callback needs iOS 17.4",
                ),
                row(
                    "airspace: GpuSurface",
                    NotImplemented,
                    "falls back to Embedded: WKWebView's layer is composed by Core Animation above \
                     the FerroUI layer, and the window's layer tree has no slot for a layer under \
                     FerroUI content yet",
                ),
                row(
                    "airspace: Offscreen",
                    NotImplemented,
                    "falls back to Embedded; a CPU copy of the frames is not used",
                ),
                row("snapshots", Implemented, "takeSnapshotWithConfiguration as PNG"),
                row(
                    "status text",
                    Partial,
                    "the link under a pointer (trackpad or mouse), reported by a script",
                ),
                row(
                    "per-instance proxy",
                    Implemented,
                    "proxyConfigurations of a data store per identifier (iOS 17 and later; \
                     ignored before)",
                ),
                row("new-window requests", Implemented, "WKUIDelegate createWebView"),
            ],
            WebViewPlatform::Linux => &[
                row(
                    "web dialog and authentication broker",
                    Implemented,
                    "a FerroUI window with a web view (X11)",
                ),
                row(
                    "system sign-in session",
                    NotImplemented,
                    "authenticate_with_system_session_async uses the web dialog",
                ),
                row(
                    "airspace: GpuSurface",
                    Partial,
                    "with the wpe feature and WPE WebKit installed, WPEBackend-fdo exports DMA-BUF \
                     frames on Wayland and X11 into FerroUI's scene on Skia, Vello and ProGPU (#1753); \
                     without WPE WebKit, falls back to Embedded (WebKitGTK)",
                ),
                row(
                    "airspace: Offscreen",
                    Partial,
                    "the same WPE WebKit DMA-BUF frame path into FerroUI's scene; without WPE WebKit, \
                     falls back to Embedded (no CPU snapshot copy)",
                ),
                row(
                    "snapshots",
                    Implemented,
                    "webkit_web_view_get_snapshot, encoded as PNG by cairo",
                ),
                row(
                    "status text",
                    Implemented,
                    "the link of mouse-target-changed",
                ),
                row(
                    "per-instance proxy",
                    Implemented,
                    "a web context of its own with custom network proxy settings",
                ),
                row(
                    "new-window requests",
                    Implemented,
                    "the create signal, answered without a view",
                ),
            ],
            WebViewPlatform::Android => &[
                row(
                    "web dialog and authentication broker",
                    Partial,
                    "the broker runs in a web view; the system session is the better choice",
                ),
                row(
                    "system sign-in session",
                    Implemented,
                    "a Custom Tab; the callback comes back as an activation, so the application \
                     declares an intent filter for it",
                ),
                row(
                    "airspace: GpuSurface",
                    NotImplemented,
                    "falls back to Embedded: android.webkit.WebView draws in the view hierarchy, \
                     and rendering it into a SurfaceControl or VirtualDisplay surface that \
                     FerroUI composes is not done yet",
                ),
                row(
                    "airspace: Offscreen",
                    NotImplemented,
                    "falls back to Embedded; a CPU copy of the frames is not used",
                ),
                row(
                    "snapshots",
                    Implemented,
                    "PixelCopy of the window (Android 8), else the view drawn into a bitmap",
                ),
                row(
                    "status text",
                    Partial,
                    "the link under a pointer (mouse or stylus), reported by a script",
                ),
                row(
                    "per-instance proxy",
                    Partial,
                    "ProxyController of androidx.webkit when the application has it; it applies \
                     to every web view of the process",
                ),
                row(
                    "new-window requests",
                    Implemented,
                    "onCreateWindow, answered with a web view that only reads the address",
                ),
            ],
            WebViewPlatform::Browser => &[
                row(
                    "web dialog and authentication broker",
                    NotApplicable,
                    "the page is the browser's; the system session is a popup of the browser",
                ),
                row(
                    "system sign-in session",
                    Implemented,
                    "a popup window, read again at a callback of the application's own origin",
                ),
                row(
                    "airspace: GpuSurface",
                    NotApplicable,
                    "an iframe over the canvas, composed by the browser",
                ),
                row(
                    "airspace: Offscreen",
                    NotApplicable,
                    "a cross-origin frame cannot be drawn",
                ),
                row(
                    "snapshots",
                    NotApplicable,
                    "a cross-origin frame cannot be read",
                ),
                row(
                    "status text",
                    Partial,
                    "the link under the pointer, for documents given as text",
                ),
                row("per-instance proxy", NotApplicable, "the browser's network"),
                row(
                    "new-window requests",
                    Partial,
                    "links with a target and window.open, for documents given as text",
                ),
            ],
        };
        common.into_iter().chain(specific.iter().copied()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_states_every_feature() {
        for platform in [
            WebViewPlatform::Windows,
            WebViewPlatform::MacOS,
            WebViewPlatform::IOS,
            WebViewPlatform::Linux,
            WebViewPlatform::Android,
            WebViewPlatform::Browser,
        ] {
            let rows = WebViewDiagnostics::platform_status(platform);
            for feature in [
                "snapshots",
                "status text",
                "per-instance proxy",
                "new-window requests",
                "web dialog and authentication broker",
                "system sign-in session",
                "airspace: GpuSurface",
                "airspace: Offscreen",
            ] {
                assert!(
                    rows.iter().any(|r| r.feature == feature),
                    "{platform:?} {feature}"
                );
            }
            assert!(rows.iter().all(|r| !r.note.is_empty()));
        }
        assert!(WebViewDiagnostics::current_platform().is_some());
    }

    /// The table states what the engine of this platform says it can do.
    #[test]
    fn the_table_of_this_platform_matches_its_engine() {
        let (Some(platform), Some(factory)) = (
            WebViewDiagnostics::current_platform(),
            crate::engines::default_factory(),
        ) else {
            return;
        };
        let capabilities = factory.capabilities();
        let rows = WebViewDiagnostics::platform_status(platform);
        let state_of = |feature: &str| {
            rows.iter()
                .find(|row| row.feature == feature)
                .map(|row| row.state)
                .unwrap_or(NotApplicable)
        };
        let is_available = |feature: &str| matches!(state_of(feature), Implemented | Partial);
        assert_eq!(is_available("snapshots"), capabilities.snapshot);
        assert_eq!(is_available("status text"), capabilities.status_text);
        assert_eq!(
            is_available("new-window requests"),
            capabilities.new_window_requests
        );
        let has_gpu_surface = capabilities
            .airspace_modes
            .contains(&crate::WebViewAirspaceMode::GpuSurface);
        match state_of("airspace: GpuSurface") {
            Implemented => assert!(has_gpu_surface),
            Partial => {}
            NotImplemented | NotApplicable => assert!(!has_gpu_surface),
        }
        assert_eq!(
            is_available("system sign-in session"),
            crate::engines::has_system_authentication()
        );
    }
}
