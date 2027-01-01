//! Cross-platform UI automation, all-input simulation, visual annotation, video recording, and
//! scriptable integration testing framework for FerroUI applications.
//!
//! `ferroui-automation` works uniformly across **Desktop (macOS, Windows, Linux)**, **Headless CI**,
//! **Browser (WebAssembly via Chrome DevTools Protocol)**, **Android (ADB + loopback TCP)**, and
//! **iOS Simulator (`xcrun simctl` + loopback TCP)** — with optional native OS-level input & screen
//! capture backends (`os` feature).
//!
//! # Quick Start (Fluent Rust DSL)
//!
//! ```rust,no_run
//! # #[cfg(feature = "client")]
//! # fn example() -> ferroui_automation::Result<()> {
//! use ferroui_automation::prelude::*;
//! use std::time::Duration;
//!
//! let mut session = Session::launch_desktop(LaunchConfig::new("target/debug/my-app"))?;
//! session.start_video("My Flow");
//!
//! session.find(by::id("SearchBox")).click()?;
//! session.find(by::id("SearchBox")).type_text("Buttons")?;
//! session.keyboard().press("Enter").perform()?;
//! session.find(by::role("Button").with_text("Submit")).annotate("CTA", Rgba::BLUE)?;
//! session.capture_video_frame("Submit button highlighted", 400)?;
//! session.save_video("target/my_flow.apng", VideoFormat::Apng)?;
//! # Ok(())
//! # }
//! ```

pub mod annotation;
pub mod error;
#[cfg(feature = "golden")]
pub mod golden;
pub mod protocol;
pub mod report;
pub mod script;
pub mod selector;
pub mod video;
pub mod xpath;

#[cfg(feature = "host")]
pub mod host;

#[cfg(all(feature = "server", not(target_arch = "wasm32")))]
pub mod server;

#[cfg(all(feature = "browser-bridge", target_arch = "wasm32"))]
pub mod browser_bridge;

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
pub mod cdp_bridge;

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
pub mod driver;

#[cfg(all(feature = "headless", not(target_arch = "wasm32")))]
pub mod headless;

#[cfg(all(feature = "os", not(target_arch = "wasm32")))]
pub mod os;

#[cfg(all(feature = "appium", not(target_arch = "wasm32")))]
pub mod appium;

#[cfg(all(feature = "client", not(target_arch = "wasm32")))]
pub mod session;

#[cfg(test)]
mod tests;

#[cfg(all(
    test,
    not(target_arch = "wasm32"),
    feature = "appium",
    feature = "os",
    feature = "golden",
    feature = "server",
    feature = "client"
))]
mod lean_formal_tests;

pub use error::{AutomationError, Result};

/// Convenient imports for writing automation tests and scripts.
pub mod prelude {
    pub use crate::annotation::{Annotation, ImageBuffer, PixelDiff, Rgba};
    pub use crate::error::{AutomationError, Result};
    #[cfg(feature = "golden")]
    pub use crate::golden::{
        compare_images, GoldenComparison, GoldenManifest, GoldenMode, GoldenOptions, GoldenRecord,
        GoldenReport, GoldenStatus, GoldenSuite, MaskRegion,
    };
    pub use crate::protocol::{
        AutomationPattern, ElementInfo, FrameStatsDto, GamepadButton, InputCommand, KeyDeviceKind,
        Modifiers, MouseButton, NodeId, PenPhase, PenSample, PointF, RectF, SizeF, TouchContact,
        TouchPhase, TreeKind, VisualAuditReport, VisualFindingDto, WindowInfo, WindowStateDto,
    };
    pub use crate::report::{ArtifactRef, CaseReport, CaseStatus, StepRecord, TestReport};
    pub use crate::script::{ScriptAction, ScriptStep, ScriptSuite};
    pub use crate::selector::{by, Selector};
    pub use crate::video::{VideoArtifact, VideoFormat, VideoRecorder};

    #[cfg(all(feature = "client", not(target_arch = "wasm32")))]
    pub use crate::cdp_bridge::{
        CdpBridgeConfig, CdpBridgeServer, CdpRoute, ProjectedElement,
    };
    #[cfg(all(feature = "client", not(target_arch = "wasm32")))]
    pub use crate::driver::{
        AndroidAdbDriver, AutomationDriver, BrowserCdpDriver, BrowserLaunchConfig, IosSimDriver,
        LaunchConfig, TcpDriver,
    };
    #[cfg(all(feature = "headless", not(target_arch = "wasm32")))]
    pub use crate::headless::HeadlessDriver;
    #[cfg(all(feature = "os", not(target_arch = "wasm32")))]
    pub use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
    #[cfg(all(feature = "appium", not(target_arch = "wasm32")))]
    pub use crate::appium::{
        ActionChains, ActionSequence, AppiumDriver, AppiumServer, BidiConnection, BidiErrorCode,
        By, Capabilities, Cookie, DriverFactory, KeyInput, Keys, Origin, Orientation, PointerInput,
        PointerKind, Rect, ScreenRecordingOptions, Timeouts, WebDriverErrorCode, WebElement,
        WheelInput, BIDI_MODULES, W3C_ELEMENT_KEY, W3C_SHADOW_KEY,
    };
    #[cfg(all(feature = "client", not(target_arch = "wasm32")))]
    pub use crate::session::{Expect, Locator, Session};
}
