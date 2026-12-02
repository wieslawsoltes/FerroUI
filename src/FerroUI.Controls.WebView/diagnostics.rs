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
    /// for the airspace modes, snapshots, status text and proxies.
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
                    "airspace: GpuSurface, Offscreen",
                    NotImplemented,
                    "falls back to Embedded",
                ),
                row(
                    "snapshots",
                    NotImplemented,
                    "CapturePreview of WebView2 is not wired yet",
                ),
                row(
                    "status text",
                    NotImplemented,
                    "StatusBarTextChanged of WebView2 is not wired yet",
                ),
                row(
                    "per-instance proxy",
                    NotImplemented,
                    "the --proxy-server argument of the environment is not wired yet",
                ),
            ],
            WebViewPlatform::MacOS => &[
                row(
                    "web dialog and authentication broker",
                    Implemented,
                    "a FerroUI window with a web view",
                ),
                row(
                    "airspace: GpuSurface, Offscreen",
                    NotImplemented,
                    "falls back to Embedded",
                ),
                row(
                    "snapshots",
                    NotImplemented,
                    "takeSnapshotWithConfiguration is not wired yet",
                ),
                row(
                    "status text",
                    NotApplicable,
                    "WKWebView reports no status text",
                ),
                row(
                    "per-instance proxy",
                    NotImplemented,
                    "proxyConfigurations of the data store (macOS 14) is not wired yet",
                ),
            ],
            WebViewPlatform::IOS => &[
                row(
                    "web dialog and authentication broker",
                    Partial,
                    "the broker runs in a web view; ASWebAuthenticationSession is not used yet",
                ),
                row(
                    "airspace: GpuSurface, Offscreen",
                    NotImplemented,
                    "falls back to Embedded",
                ),
                row(
                    "snapshots",
                    NotImplemented,
                    "takeSnapshotWithConfiguration is not wired yet",
                ),
                row(
                    "status text",
                    NotApplicable,
                    "WKWebView reports no status text",
                ),
                row(
                    "per-instance proxy",
                    NotImplemented,
                    "proxyConfigurations of the data store (iOS 17) is not wired yet",
                ),
            ],
            WebViewPlatform::Linux => &[
                row(
                    "web dialog and authentication broker",
                    Implemented,
                    "a FerroUI window with a web view (X11)",
                ),
                row(
                    "airspace: GpuSurface, Offscreen",
                    NotImplemented,
                    "falls back to Embedded",
                ),
                row(
                    "snapshots",
                    NotImplemented,
                    "webkit_web_view_get_snapshot is not wired yet",
                ),
                row(
                    "status text",
                    NotImplemented,
                    "mouse-target-changed of WebKitGTK is not wired yet",
                ),
                row(
                    "per-instance proxy",
                    NotImplemented,
                    "the proxy settings of the network session are not wired yet",
                ),
            ],
            WebViewPlatform::Android => &[
                row(
                    "web dialog and authentication broker",
                    Partial,
                    "the broker runs in a web view; Custom Tabs are not used",
                ),
                row(
                    "airspace: GpuSurface, Offscreen",
                    NotImplemented,
                    "falls back to Embedded",
                ),
                row(
                    "snapshots",
                    NotApplicable,
                    "NativeWebView has none on Android",
                ),
                row(
                    "status text",
                    NotApplicable,
                    "android.webkit.WebView reports no status text",
                ),
                row(
                    "per-instance proxy",
                    NotApplicable,
                    "the proxy of android.webkit is per process",
                ),
            ],
            WebViewPlatform::Browser => &[
                row(
                    "web dialog and authentication broker",
                    NotApplicable,
                    "the page is the browser's; a popup of the browser would be used",
                ),
                row(
                    "airspace: GpuSurface, Offscreen",
                    NotApplicable,
                    "an iframe over the canvas",
                ),
                row(
                    "snapshots",
                    NotApplicable,
                    "a cross-origin frame cannot be read",
                ),
                row(
                    "status text",
                    NotApplicable,
                    "an iframe reports no status text",
                ),
                row("per-instance proxy", NotApplicable, "the browser's network"),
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
                "web dialog and authentication broker",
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
}
