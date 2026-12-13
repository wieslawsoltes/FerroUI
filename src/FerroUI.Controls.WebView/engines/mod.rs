//! The web engine of each platform.

use crate::engine::{IWebViewEngineFactory, WebViewError};
use std::rc::Rc;

#[cfg(any(
    target_vendor = "apple",
    windows,
    target_os = "android",
    target_os = "linux",
    all(target_arch = "wasm32", target_os = "unknown"),
    test
))]
pub(crate) mod bridge;

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_frames;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod android_frames;
#[cfg(any(target_os = "android", test))]
mod android_input;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod browser;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(target_os = "linux", feature = "wpe"))]
mod linux_wpe;
#[cfg(target_os = "linux")]
mod wpe_input;

/// The engine of this platform, or `None` where the crate has none.
pub fn default_factory() -> Option<Rc<dyn IWebViewEngineFactory>> {
    #[cfg(target_vendor = "apple")]
    {
        Some(Rc::new(apple::AppleEngineFactory))
    }
    #[cfg(windows)]
    {
        Some(Rc::new(windows::WindowsEngineFactory))
    }
    #[cfg(target_os = "android")]
    {
        Some(Rc::new(android::AndroidEngineFactory))
    }
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    {
        Some(Rc::new(browser::BrowserEngineFactory))
    }
    #[cfg(all(target_os = "linux", feature = "wpe"))]
    {
        // WPE WebKit for the frame modes where it is installed, WebKitGTK otherwise (#1753).
        Some(Rc::new(linux_wpe::LinuxFrameEngineFactory::new()))
    }
    #[cfg(all(target_os = "linux", not(feature = "wpe")))]
    {
        Some(Rc::new(linux::LinuxEngineFactory))
    }
    #[cfg(not(any(
        target_vendor = "apple",
        windows,
        target_os = "android",
        target_os = "linux",
        all(target_arch = "wasm32", target_os = "unknown")
    )))]
    {
        None
    }
}

/// How a sign-in in the platform's own session ended.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SystemAuthenticationOutcome {
    /// The provider went to the callback address, given with its query and fragment.
    Callback(String),
    /// The user closed the session first.
    Canceled,
    /// The session failed; the text says why.
    Failed(String),
}

/// Receives the end of a sign-in in the platform's own session, on the UI thread.
pub(crate) type SystemAuthenticationCompletion = Box<dyn FnOnce(SystemAuthenticationOutcome)>;

/// Whether this platform has a sign-in session of its own (`ASWebAuthenticationSession` on Apple,
/// a Custom Tab on Android, a popup of the browser), as far as can be told before one starts.
pub(crate) fn has_system_authentication() -> bool {
    #[cfg(target_vendor = "apple")]
    {
        apple::has_system_authentication()
    }
    #[cfg(target_os = "android")]
    {
        android::has_system_authentication()
    }
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    {
        true
    }
    #[cfg(not(any(
        target_vendor = "apple",
        target_os = "android",
        all(target_arch = "wasm32", target_os = "unknown")
    )))]
    {
        false
    }
}

/// Starts a sign-in at `request_uri` in the platform's own session, which ends at an address at
/// `callback_uri`. `completion` is called once, unless this returns an error.
#[allow(unused_variables)]
pub(crate) fn authenticate_in_system_session(
    request_uri: &str,
    callback_uri: &str,
    completion: SystemAuthenticationCompletion,
) -> Result<(), WebViewError> {
    #[cfg(target_vendor = "apple")]
    {
        apple::authenticate(request_uri, callback_uri, completion)
    }
    #[cfg(target_os = "android")]
    {
        android::authenticate(request_uri, callback_uri, completion)
    }
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    {
        browser::authenticate(request_uri, callback_uri, completion)
    }
    #[cfg(not(any(
        target_vendor = "apple",
        target_os = "android",
        all(target_arch = "wasm32", target_os = "unknown")
    )))]
    {
        Err(WebViewError::Unavailable(
            "this platform has no sign-in session of its own".to_owned(),
        ))
    }
}

/// A stable name for a value (FNV-1a, 64 bits), for folders and stores that belong to one
/// configuration of the engine.
#[allow(dead_code)]
pub(crate) fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The parts of a proxy address `scheme://host:port`: the scheme in lower case (`http` when none
/// is given), the host without brackets, and the port (that of the scheme when none is given).
#[allow(dead_code)]
pub(crate) fn proxy_parts(server: &str) -> Option<(String, String, u16)> {
    let server = server.trim();
    let (scheme, rest) = match server.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("http".to_owned(), server),
    };
    let rest = rest.trim_end_matches('/');
    let (host, port) = if let Some(rest) = rest.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        (host, tail.strip_prefix(':'))
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest, None),
        }
    };
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        "socks" | "socks5" => 1080,
        _ => return None,
    };
    let port = match port {
        Some(port) => port.parse().ok()?,
        None => default_port,
    };
    if host.is_empty() || host.contains(['/', '"', ' ']) {
        return None;
    }
    Some((scheme, host.to_owned(), port))
}

/// The browser arguments of a proxy for Chromium engines (WebView2).
#[allow(dead_code)]
pub(crate) fn chromium_proxy_arguments(proxy: &crate::engine::WebViewProxy) -> Option<String> {
    let (scheme, host, port) = proxy_parts(&proxy.server)?;
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    let scheme = if scheme == "socks" {
        "socks5"
    } else {
        scheme.as_str()
    };
    let mut arguments = format!("--proxy-server=\"{scheme}://{host}:{port}\"");
    let bypass: Vec<&str> = proxy
        .bypass_list
        .iter()
        .map(|host| host.trim())
        .filter(|host| !host.is_empty() && !host.contains(['"', ' ', ';']))
        .collect();
    if !bypass.is_empty() {
        arguments.push_str(&format!(" --proxy-bypass-list=\"{}\"", bypass.join(";")));
    }
    Some(arguments)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::WebViewProxy;

    #[test]
    fn a_proxy_address_gives_its_scheme_host_and_port() {
        assert_eq!(
            proxy_parts("http://proxy:8080"),
            Some(("http".into(), "proxy".into(), 8080))
        );
        assert_eq!(
            proxy_parts("proxy"),
            Some(("http".into(), "proxy".into(), 80))
        );
        assert_eq!(
            proxy_parts("SOCKS5://[::1]:9050/"),
            Some(("socks5".into(), "::1".into(), 9050))
        );
        assert_eq!(
            proxy_parts("https://p.example"),
            Some(("https".into(), "p.example".into(), 443))
        );
        assert_eq!(proxy_parts("ftp://p:21"), None);
        assert_eq!(proxy_parts("http://:80"), None);
        assert_eq!(proxy_parts("http://p:x"), None);
    }

    #[test]
    fn a_proxy_becomes_chromium_arguments() {
        let proxy = WebViewProxy {
            server: "socks://[::1]:1080".into(),
            bypass_list: vec![
                "localhost".into(),
                " ".into(),
                "*.lan".into(),
                "bad\"".into(),
            ],
        };
        assert_eq!(
            chromium_proxy_arguments(&proxy).as_deref(),
            Some("--proxy-server=\"socks5://[::1]:1080\" --proxy-bypass-list=\"localhost;*.lan\"")
        );
        assert_eq!(chromium_proxy_arguments(&WebViewProxy::default()), None);
    }

    #[test]
    fn the_stable_hash_is_fnv_1a() {
        assert_eq!(stable_hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(stable_hash("a"), 0xaf63_dc4c_8601_ec8c);
    }
}
