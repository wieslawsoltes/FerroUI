//! The share UI of the platform: the Sharesheet of Android, the activity view of iOS, the sharing
//! service picker of macOS, the share UI of Windows and `navigator.share` in the browser
//! (docs/porting/native-os-integration.md, #1846). An optional feature of the platform
//! implementation of a top level, which `DataTransferManager` uses; a platform without it has no
//! share UI, and `DataTransferManager::is_supported` says so.

use crate::input::{DataPackage, LocalBoxFuture};
use ferroui_geometry::Rect;
use std::rc::Rc;

/// The theme of the share UI (WinUI's `ShareUITheme`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShareUITheme {
    /// The theme of the system.
    #[default]
    Default,
    Light,
    Dark,
}

/// How the share UI is shown (WinUI's `ShareUIOptions`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShareUIOptions {
    /// The element the share UI belongs to, in device-independent pixels of the top level: the
    /// popover of iPadOS and the picker of macOS point at it, Windows places its flyout beside it.
    /// `None` shows the share UI where the platform places it.
    pub selection_rect: Option<Rect>,
    pub theme: ShareUITheme,
}

impl ShareUIOptions {
    /// The options with the share UI anchored at `rect`.
    pub fn with_selection_rect(mut self, rect: Rect) -> Self {
        self.selection_rect = Some(rect);
        self
    }

    /// The options with the share UI in `theme`.
    pub fn with_theme(mut self, theme: ShareUITheme) -> Self {
        self.theme = theme;
        self
    }
}

/// What the application asks the share UI of the platform to show.
#[derive(Clone, Debug)]
pub struct ShareRequest {
    /// The data to share; never empty.
    pub data: Rc<DataPackage>,
    pub options: ShareUIOptions,
}

/// How a share ended, when it did not fail.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShareResult {
    /// The user chose a target and the data went to it (WinUI's `DataPackage.ShareCompleted`).
    Shared {
        /// The target, where the platform tells: the package name and activity of Android, the
        /// activity type of iOS, the service of macOS, the application user model ID of Windows.
        /// `None` where the platform does not tell (the browser).
        target_id: Option<String>,
    },
    /// The user closed the share UI without sharing (WinUI's `DataPackage.ShareCanceled`).
    Cancelled,
}

/// Why a share failed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShareError {
    /// The top level has no share UI of the platform (`DataTransferManager::is_supported`).
    NotSupported,
    /// The `DataRequested` handlers put no data in the package.
    NoData,
    /// A `DataRequested` handler failed the request with this text, for the user
    /// (`DataRequest::fail_with_display_text`).
    Failed(String),
    /// The platform could not show the share UI or hand the data over; its message.
    Platform(String),
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSupported => f.write_str("the platform has no share UI"),
            Self::NoData => f.write_str("there is no data to share"),
            Self::Failed(text) => f.write_str(text),
            Self::Platform(message) => write!(f, "the share UI failed: {message}"),
        }
    }
}

impl std::error::Error for ShareError {}

/// The share UI of the platform, an optional feature of the platform implementation of a top
/// level. The platform lists the targets; FerroUI never lists them itself.
pub trait IShareImpl {
    /// Whether the share UI can be shown on this system (the browser has `navigator.share`, the
    /// version of the system has the share UI). `true` by default.
    fn is_supported(&self) -> bool {
        true
    }

    /// Shows the share UI with the data of the request, on the UI thread. Resolves when the user
    /// shared the data or closed the share UI. The call itself is made synchronously within the
    /// user's gesture where the application did not defer its `DataRequested` handler, so a
    /// platform that needs a gesture (the browser) starts the share before returning the future.
    fn show_share_ui(&self, request: ShareRequest) -> LocalBoxFuture<Result<ShareResult, ShareError>>;
}
