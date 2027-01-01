//! 100% W3C WebDriver + Appium 2/3 compatible public API and REST HTTP server.
//!
//! Provides:
//! - [`AppiumDriver`] & [`WebElement`] — full Rust client matching official Appium/WebDriver APIs,
//!   usable both over real HTTP (`AppiumDriver::connect("http://127.0.0.1:4723", caps)`) against
//!   any Appium/WebDriver server AND directly over any FerroUI [`crate::driver::AutomationDriver`].
//! - [`AppiumServer`] — zero-dependency W3C WebDriver + Appium 2/3 HTTP/1.1 REST server that lets
//!   standard Python (`appium-python-client`), Node.js (`webdriverio`), Java, C#, Appium Inspector,
//!   or Rust [`AppiumDriver`] drive any FerroUI app on Desktop, Browser, Android, iOS, or Headless.
//! - [`By`] — all 12 W3C + Appium locator strategies (`id`, `accessibility id`, `name`, `class name`,
//!   `tag name`, `css selector`, `xpath`, `link text`, `partial link text`, `-android uiautomator`,
//!   `-ios predicate string`, `-ios class chain`).
//! - [`ActionChains`], [`PointerInput`], [`KeyInput`], [`WheelInput`] — complete W3C WebDriver
//!   Actions API supporting mouse, multi-touch, pen/stylus (pressure/tilt/twist), wheel, and keyboard.

pub mod actions;
pub mod bidi;
pub mod client;
pub mod server;
pub mod source_xml;

pub use actions::{ActionChains, ActionSequence, KeyInput, Origin, PointerInput, PointerKind, WheelInput};
pub use bidi::{BidiConnection, BidiErrorCode, BIDI_MODULES};
pub use client::{AppiumDriver, WebElement};
pub use server::{AppiumDispatcher, AppiumServer, DriverFactory};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Standard W3C WebDriver element identifier key (`element-6066-11e4-a52e-4f735466cecf`).
pub const W3C_ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

/// Standard W3C WebDriver Level 2 shadow root identifier key (`shadow-6066-11e4-a52e-4f735466cecf`).
pub const W3C_SHADOW_KEY: &str = "shadow-6066-11e4-a52e-4f735466cecf";

/// Legacy JSON Wire Protocol element key (returned alongside W3C key for legacy Appium clients).
pub const LEGACY_ELEMENT_KEY: &str = "ELEMENT";

/// All W3C WebDriver & Appium 2/3 locator strategies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    /// Element `id` / `AutomationId` / `x:Name`.
    Id(String),
    /// Appium `"accessibility id"` (`AutomationId`, `Name`, or `AutomationName`).
    AccessibilityId(String),
    /// Element `name` or `AutomationName`.
    Name(String),
    /// Control type / class name (e.g., `"Button"`, `"CheckBox"`, `"TextBox"`).
    ClassName(String),
    /// Control tag / type name.
    TagName(String),
    /// CSS selector (`#id`, `.class`, `Type`, `Type#id.class`, `A B`, `A > B`, `[attr="val"]`).
    CssSelector(String),
    /// Full XPath 1.0 expression evaluated over the live UI hierarchy.
    XPath(String),
    /// Exact visible text match (`"link text"`).
    LinkText(String),
    /// Substring visible text match (`"partial link text"`).
    PartialLinkText(String),
    /// Appium Android UiAutomator selector (`new UiSelector().resourceId("...")...`).
    AndroidUiAutomator(String),
    /// Appium iOS NSPredicate string (`type == 'XCUIElementTypeButton' AND label CONTAINS '...'`).
    IosPredicateString(String),
    /// Appium iOS Class Chain (``**/XCUIElementTypeButton[`label == "..."`][1]``).
    IosClassChain(String),
    /// Native FerroUI selector syntax (`-ferroui selector`).
    FerroUi(String),
}

impl By {
    pub fn id(v: impl Into<String>) -> Self {
        Self::Id(v.into())
    }
    pub fn accessibility_id(v: impl Into<String>) -> Self {
        Self::AccessibilityId(v.into())
    }
    pub fn name(v: impl Into<String>) -> Self {
        Self::Name(v.into())
    }
    pub fn class_name(v: impl Into<String>) -> Self {
        Self::ClassName(v.into())
    }
    pub fn tag_name(v: impl Into<String>) -> Self {
        Self::TagName(v.into())
    }
    pub fn css(v: impl Into<String>) -> Self {
        Self::CssSelector(v.into())
    }
    pub fn xpath(v: impl Into<String>) -> Self {
        Self::XPath(v.into())
    }
    pub fn link_text(v: impl Into<String>) -> Self {
        Self::LinkText(v.into())
    }
    pub fn partial_link_text(v: impl Into<String>) -> Self {
        Self::PartialLinkText(v.into())
    }
    pub fn android_uiautomator(v: impl Into<String>) -> Self {
        Self::AndroidUiAutomator(v.into())
    }
    pub fn ios_predicate(v: impl Into<String>) -> Self {
        Self::IosPredicateString(v.into())
    }
    pub fn ios_class_chain(v: impl Into<String>) -> Self {
        Self::IosClassChain(v.into())
    }
    pub fn ferroui(v: impl Into<String>) -> Self {
        Self::FerroUi(v.into())
    }

    /// Returns the W3C/Appium `(using, value)` wire pair.
    pub fn to_wire(&self) -> (&'static str, &str) {
        match self {
            Self::Id(v) => ("id", v),
            Self::AccessibilityId(v) => ("accessibility id", v),
            Self::Name(v) => ("name", v),
            Self::ClassName(v) => ("class name", v),
            Self::TagName(v) => ("tag name", v),
            Self::CssSelector(v) => ("css selector", v),
            Self::XPath(v) => ("xpath", v),
            Self::LinkText(v) => ("link text", v),
            Self::PartialLinkText(v) => ("partial link text", v),
            Self::AndroidUiAutomator(v) => ("-android uiautomator", v),
            Self::IosPredicateString(v) => ("-ios predicate string", v),
            Self::IosClassChain(v) => ("-ios class chain", v),
            Self::FerroUi(v) => ("-ferroui selector", v),
        }
    }

    /// Parses a W3C/Appium `(using, value)` pair into a typed [`By`] strategy.
    pub fn from_wire(using: &str, value: &str) -> Option<Self> {
        Some(match using {
            "id" => Self::Id(value.to_owned()),
            "accessibility id" => Self::AccessibilityId(value.to_owned()),
            "name" => Self::Name(value.to_owned()),
            "class name" => Self::ClassName(value.to_owned()),
            "tag name" => Self::TagName(value.to_owned()),
            "css selector" => Self::CssSelector(value.to_owned()),
            "xpath" => Self::XPath(value.to_owned()),
            "link text" => Self::LinkText(value.to_owned()),
            "partial link text" => Self::PartialLinkText(value.to_owned()),
            "-android uiautomator" => Self::AndroidUiAutomator(value.to_owned()),
            "-ios predicate string" => Self::IosPredicateString(value.to_owned()),
            "-ios class chain" => Self::IosClassChain(value.to_owned()),
            "-ferroui selector" => Self::FerroUi(value.to_owned()),
            _ => return None,
        })
    }
}

/// W3C WebDriver standard Unicode Private Use Area special key codepoints (`\uE000`–`\uE05D`).
pub struct Keys;

impl Keys {
    pub const NULL: &'static str = "\u{E000}";
    pub const CANCEL: &'static str = "\u{E001}";
    pub const HELP: &'static str = "\u{E002}";
    pub const BACKSPACE: &'static str = "\u{E003}";
    pub const TAB: &'static str = "\u{E004}";
    pub const CLEAR: &'static str = "\u{E005}";
    pub const RETURN: &'static str = "\u{E006}";
    pub const ENTER: &'static str = "\u{E007}";
    pub const SHIFT: &'static str = "\u{E008}";
    pub const CONTROL: &'static str = "\u{E009}";
    pub const ALT: &'static str = "\u{E00A}";
    pub const PAUSE: &'static str = "\u{E00B}";
    pub const ESCAPE: &'static str = "\u{E00C}";
    pub const SPACE: &'static str = "\u{E00D}";
    pub const PAGE_UP: &'static str = "\u{E00E}";
    pub const PAGE_DOWN: &'static str = "\u{E00F}";
    pub const END: &'static str = "\u{E010}";
    pub const HOME: &'static str = "\u{E011}";
    pub const ARROW_LEFT: &'static str = "\u{E012}";
    pub const ARROW_UP: &'static str = "\u{E013}";
    pub const ARROW_RIGHT: &'static str = "\u{E014}";
    pub const ARROW_DOWN: &'static str = "\u{E015}";
    pub const INSERT: &'static str = "\u{E016}";
    pub const DELETE: &'static str = "\u{E017}";
    pub const SEMICOLON: &'static str = "\u{E018}";
    pub const EQUALS: &'static str = "\u{E019}";
    pub const NUMPAD0: &'static str = "\u{E01A}";
    pub const NUMPAD1: &'static str = "\u{E01B}";
    pub const NUMPAD2: &'static str = "\u{E01C}";
    pub const NUMPAD3: &'static str = "\u{E01D}";
    pub const NUMPAD4: &'static str = "\u{E01E}";
    pub const NUMPAD5: &'static str = "\u{E01F}";
    pub const NUMPAD6: &'static str = "\u{E020}";
    pub const NUMPAD7: &'static str = "\u{E021}";
    pub const NUMPAD8: &'static str = "\u{E022}";
    pub const NUMPAD9: &'static str = "\u{E023}";
    pub const MULTIPLY: &'static str = "\u{E024}";
    pub const ADD: &'static str = "\u{E025}";
    pub const SEPARATOR: &'static str = "\u{E026}";
    pub const SUBTRACT: &'static str = "\u{E027}";
    pub const DECIMAL: &'static str = "\u{E028}";
    pub const DIVIDE: &'static str = "\u{E029}";
    pub const F1: &'static str = "\u{E031}";
    pub const F2: &'static str = "\u{E032}";
    pub const F3: &'static str = "\u{E033}";
    pub const F4: &'static str = "\u{E034}";
    pub const F5: &'static str = "\u{E035}";
    pub const F6: &'static str = "\u{E036}";
    pub const F7: &'static str = "\u{E037}";
    pub const F8: &'static str = "\u{E038}";
    pub const F9: &'static str = "\u{E039}";
    pub const F10: &'static str = "\u{E03A}";
    pub const F11: &'static str = "\u{E03B}";
    pub const F12: &'static str = "\u{E03C}";
    pub const META: &'static str = "\u{E03D}";
    pub const COMMAND: &'static str = "\u{E03D}";

    /// Maps a W3C PUA codepoint character (W3C WebDriver §15.4.2) to its FerroUI key name, if special.
    pub fn decode_pua(ch: char) -> Option<&'static str> {
        Some(match ch {
            '\u{E001}' => "Cancel",
            '\u{E002}' => "Help",
            '\u{E003}' => "Back",
            '\u{E004}' => "Tab",
            '\u{E005}' => "Clear",
            '\u{E006}' | '\u{E007}' => "Enter",
            '\u{E008}' | '\u{E050}' => "Shift",
            '\u{E009}' | '\u{E051}' => "Control",
            '\u{E00A}' | '\u{E052}' => "Alt",
            '\u{E00B}' => "Pause",
            '\u{E00C}' => "Escape",
            '\u{E00D}' => "Space",
            '\u{E00E}' | '\u{E054}' => "PageUp",
            '\u{E00F}' | '\u{E055}' => "PageDown",
            '\u{E010}' | '\u{E056}' => "End",
            '\u{E011}' | '\u{E057}' => "Home",
            '\u{E012}' | '\u{E058}' => "Left",
            '\u{E013}' | '\u{E059}' => "Up",
            '\u{E014}' | '\u{E05A}' => "Right",
            '\u{E015}' | '\u{E05B}' => "Down",
            '\u{E016}' | '\u{E05C}' => "Insert",
            '\u{E017}' | '\u{E05D}' => "Delete",
            '\u{E018}' => "OemSemicolon",
            '\u{E019}' => "OemPlus",
            '\u{E01A}' => "NumPad0",
            '\u{E01B}' => "NumPad1",
            '\u{E01C}' => "NumPad2",
            '\u{E01D}' => "NumPad3",
            '\u{E01E}' => "NumPad4",
            '\u{E01F}' => "NumPad5",
            '\u{E020}' => "NumPad6",
            '\u{E021}' => "NumPad7",
            '\u{E022}' => "NumPad8",
            '\u{E023}' => "NumPad9",
            '\u{E024}' => "Multiply",
            '\u{E025}' => "Add",
            '\u{E026}' => "Separator",
            '\u{E027}' => "Subtract",
            '\u{E028}' => "Decimal",
            '\u{E029}' => "Divide",
            '\u{E031}' => "F1",
            '\u{E032}' => "F2",
            '\u{E033}' => "F3",
            '\u{E034}' => "F4",
            '\u{E035}' => "F5",
            '\u{E036}' => "F6",
            '\u{E037}' => "F7",
            '\u{E038}' => "F8",
            '\u{E039}' => "F9",
            '\u{E03A}' => "F10",
            '\u{E03B}' => "F11",
            '\u{E03C}' => "F12",
            '\u{E03D}' | '\u{E053}' => "Meta",
            _ => return None,
        })
    }
}

/// W3C WebDriver & Appium 2/3 Capabilities builder (`alwaysMatch` + `firstMatch`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    #[serde(flatten)]
    pub always_match: Map<String, Value>,
}

impl Capabilities {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn platform_name(mut self, name: impl Into<String>) -> Self {
        self.always_match
            .insert("platformName".to_owned(), Value::String(name.into()));
        self
    }

    pub fn automation_name(mut self, name: impl Into<String>) -> Self {
        self.always_match
            .insert("appium:automationName".to_owned(), Value::String(name.into()));
        self
    }

    pub fn app(mut self, path: impl Into<String>) -> Self {
        self.always_match
            .insert("appium:app".to_owned(), Value::String(path.into()));
        self
    }

    pub fn device_name(mut self, name: impl Into<String>) -> Self {
        self.always_match
            .insert("appium:deviceName".to_owned(), Value::String(name.into()));
        self
    }

    pub fn udid(mut self, udid: impl Into<String>) -> Self {
        self.always_match
            .insert("appium:udid".to_owned(), Value::String(udid.into()));
        self
    }

    pub fn browser_name(mut self, name: impl Into<String>) -> Self {
        self.always_match
            .insert("browserName".to_owned(), Value::String(name.into()));
        self
    }

    pub fn new_command_timeout_secs(mut self, secs: u64) -> Self {
        self.always_match
            .insert("appium:newCommandTimeout".to_owned(), json!(secs));
        self
    }

    /// Connects a remote AppiumServer session to a running FerroUI automation TCP server (`host:port`).
    pub fn ferroui_addr(mut self, addr: impl Into<String>) -> Self {
        self.always_match
            .insert("ferroui:addr".to_owned(), Value::String(addr.into()));
        self
    }

    pub fn ferroui_token(mut self, token: impl Into<String>) -> Self {
        self.always_match
            .insert("ferroui:token".to_owned(), Value::String(token.into()));
        self
    }

    pub fn ferroui_site_dir(mut self, dir: impl Into<String>) -> Self {
        self.always_match
            .insert("ferroui:siteDir".to_owned(), Value::String(dir.into()));
        self
    }

    /// Requests W3C WebDriver BiDi WebSocket session negotiation (`webSocketUrl: true`).
    pub fn web_socket_url(mut self, enable: bool) -> Self {
        self.always_match
            .insert("webSocketUrl".to_owned(), Value::Bool(enable));
        self
    }

    /// Sets the W3C vendor extension capability object `ferroui:options`.
    pub fn ferroui_options(mut self, options: Value) -> Self {
        self.always_match.insert("ferroui:options".to_owned(), options);
        self
    }

    /// Advertises a CDP endpoint (`ferroui:cdpEndpoint`) surfaced as `se:cdp` for Selenium 4.
    pub fn ferroui_cdp_endpoint(mut self, url: impl Into<String>) -> Self {
        self.always_match
            .insert("ferroui:cdpEndpoint".to_owned(), Value::String(url.into()));
        self
    }

    pub fn set(mut self, key: impl Into<String>, value: Value) -> Self {
        self.always_match.insert(key.into(), value);
        self
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.always_match.get(key).and_then(Value::as_str)
    }

    /// Serializes into a standard W3C `POST /session` request body.
    pub fn to_w3c_new_session_body(&self) -> Value {
        json!({
            "capabilities": {
                "alwaysMatch": self.always_match,
                "firstMatch": [{}]
            }
        })
    }
}

/// W3C WebDriver session timeouts (in milliseconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timeouts {
    #[serde(default = "default_implicit_ms")]
    pub implicit: u64,
    #[serde(rename = "pageLoad", default = "default_pageload_ms")]
    pub page_load: u64,
    #[serde(default = "default_script_ms")]
    pub script: Option<u64>,
}

fn default_implicit_ms() -> u64 {
    0
}
fn default_pageload_ms() -> u64 {
    300_000
}
fn default_script_ms() -> Option<u64> {
    Some(30_000)
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            implicit: 0,
            page_load: 300_000,
            script: Some(30_000),
        }
    }
}

/// W3C WebDriver window or element rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Device/window screen orientation (`PORTRAIT` or `LANDSCAPE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Orientation {
    Portrait,
    Landscape,
}

/// W3C `GET /status` response payload.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    pub ready: bool,
    pub message: String,
}

/// Appium screen recording options (`POST /session/:id/appium/start_recording_screen`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScreenRecordingOptions {
    #[serde(rename = "timeLimit", skip_serializing_if = "Option::is_none")]
    pub time_limit_secs: Option<u64>,
    #[serde(
        rename = "frameRate",
        alias = "fps",
        alias = "videoFps",
        skip_serializing_if = "Option::is_none"
    )]
    pub frame_rate: Option<u32>,
    #[serde(rename = "videoFormat", skip_serializing_if = "Option::is_none")]
    pub video_format: Option<String>,
}

/// Log entry returned by `POST /session/:id/se/log`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: u64,
    pub level: String,
    pub message: String,
}

/// Standard W3C WebDriver Level 1 & Level 2 cookie payload (§14).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default)]
    pub secure: bool,
    #[serde(rename = "httpOnly", default)]
    pub http_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiry: Option<u64>,
    #[serde(rename = "sameSite", default, skip_serializing_if = "Option::is_none")]
    pub same_site: Option<String>,
}

/// Standard W3C WebDriver Level 1 & Level 2 error codes & HTTP status mapping (W3C WebDriver §6.6, all 28 codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebDriverErrorCode {
    DetachedShadowRoot,
    ElementClickIntercepted,
    ElementNotInteractable,
    InsecureCertificate,
    InvalidArgument,
    InvalidCookieDomain,
    InvalidElementState,
    InvalidSelector,
    InvalidSessionId,
    JavascriptError,
    MoveTargetOutOfBounds,
    NoSuchAlert,
    NoSuchCookie,
    NoSuchElement,
    NoSuchFrame,
    NoSuchShadowRoot,
    NoSuchWindow,
    ScriptTimeout,
    SessionNotCreated,
    StaleElementReference,
    Timeout,
    UnableToCaptureScreen,
    UnableToSetCookie,
    UnexpectedAlertOpen,
    UnknownCommand,
    UnknownError,
    UnknownMethod,
    UnsupportedOperation,
}

impl WebDriverErrorCode {
    /// Complete ordered list of all 28 standard W3C WebDriver Level 1 & Level 2 §6.6 error codes.
    pub const ALL: [Self; 28] = [
        Self::DetachedShadowRoot,
        Self::ElementClickIntercepted,
        Self::ElementNotInteractable,
        Self::InsecureCertificate,
        Self::InvalidArgument,
        Self::InvalidCookieDomain,
        Self::InvalidElementState,
        Self::InvalidSelector,
        Self::InvalidSessionId,
        Self::JavascriptError,
        Self::MoveTargetOutOfBounds,
        Self::NoSuchAlert,
        Self::NoSuchCookie,
        Self::NoSuchElement,
        Self::NoSuchFrame,
        Self::NoSuchShadowRoot,
        Self::NoSuchWindow,
        Self::ScriptTimeout,
        Self::SessionNotCreated,
        Self::StaleElementReference,
        Self::Timeout,
        Self::UnableToCaptureScreen,
        Self::UnableToSetCookie,
        Self::UnexpectedAlertOpen,
        Self::UnknownCommand,
        Self::UnknownError,
        Self::UnknownMethod,
        Self::UnsupportedOperation,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DetachedShadowRoot => "detached shadow root",
            Self::ElementClickIntercepted => "element click intercepted",
            Self::ElementNotInteractable => "element not interactable",
            Self::InsecureCertificate => "insecure certificate",
            Self::InvalidArgument => "invalid argument",
            Self::InvalidCookieDomain => "invalid cookie domain",
            Self::InvalidElementState => "invalid element state",
            Self::InvalidSelector => "invalid selector",
            Self::InvalidSessionId => "invalid session id",
            Self::JavascriptError => "javascript error",
            Self::MoveTargetOutOfBounds => "move target out of bounds",
            Self::NoSuchAlert => "no such alert",
            Self::NoSuchCookie => "no such cookie",
            Self::NoSuchElement => "no such element",
            Self::NoSuchFrame => "no such frame",
            Self::NoSuchShadowRoot => "no such shadow root",
            Self::NoSuchWindow => "no such window",
            Self::ScriptTimeout => "script timeout",
            Self::SessionNotCreated => "session not created",
            Self::StaleElementReference => "stale element reference",
            Self::Timeout => "timeout",
            Self::UnableToCaptureScreen => "unable to capture screen",
            Self::UnableToSetCookie => "unable to set cookie",
            Self::UnexpectedAlertOpen => "unexpected alert open",
            Self::UnknownCommand => "unknown command",
            Self::UnknownError => "unknown error",
            Self::UnknownMethod => "unknown method",
            Self::UnsupportedOperation => "unsupported operation",
        }
    }

    /// Exact inverse of [`Self::as_str`] across all 28 W3C WebDriver §6.6 error codes.
    pub fn parse_wire(code: &str) -> Option<Self> {
        Some(match code {
            "detached shadow root" => Self::DetachedShadowRoot,
            "element click intercepted" => Self::ElementClickIntercepted,
            "element not interactable" => Self::ElementNotInteractable,
            "insecure certificate" => Self::InsecureCertificate,
            "invalid argument" => Self::InvalidArgument,
            "invalid cookie domain" => Self::InvalidCookieDomain,
            "invalid element state" => Self::InvalidElementState,
            "invalid selector" => Self::InvalidSelector,
            "invalid session id" => Self::InvalidSessionId,
            "javascript error" => Self::JavascriptError,
            "move target out of bounds" => Self::MoveTargetOutOfBounds,
            "no such alert" => Self::NoSuchAlert,
            "no such cookie" => Self::NoSuchCookie,
            "no such element" => Self::NoSuchElement,
            "no such frame" => Self::NoSuchFrame,
            "no such shadow root" => Self::NoSuchShadowRoot,
            "no such window" => Self::NoSuchWindow,
            "script timeout" => Self::ScriptTimeout,
            "session not created" => Self::SessionNotCreated,
            "stale element reference" => Self::StaleElementReference,
            "timeout" => Self::Timeout,
            "unable to capture screen" => Self::UnableToCaptureScreen,
            "unable to set cookie" => Self::UnableToSetCookie,
            "unexpected alert open" => Self::UnexpectedAlertOpen,
            "unknown command" => Self::UnknownCommand,
            "unknown error" => Self::UnknownError,
            "unknown method" => Self::UnknownMethod,
            "unsupported operation" => Self::UnsupportedOperation,
            _ => return None,
        })
    }

    pub fn http_status(self) -> u16 {
        match self {
            Self::ElementClickIntercepted
            | Self::ElementNotInteractable
            | Self::InsecureCertificate
            | Self::InvalidArgument
            | Self::InvalidCookieDomain
            | Self::InvalidElementState
            | Self::InvalidSelector => 400,
            Self::DetachedShadowRoot
            | Self::InvalidSessionId
            | Self::NoSuchAlert
            | Self::NoSuchCookie
            | Self::NoSuchElement
            | Self::NoSuchFrame
            | Self::NoSuchShadowRoot
            | Self::NoSuchWindow
            | Self::StaleElementReference
            | Self::UnknownCommand => 404,
            Self::UnknownMethod => 405,
            Self::JavascriptError
            | Self::MoveTargetOutOfBounds
            | Self::ScriptTimeout
            | Self::SessionNotCreated
            | Self::Timeout
            | Self::UnableToCaptureScreen
            | Self::UnableToSetCookie
            | Self::UnexpectedAlertOpen
            | Self::UnknownError
            | Self::UnsupportedOperation => 500,
        }
    }
}
