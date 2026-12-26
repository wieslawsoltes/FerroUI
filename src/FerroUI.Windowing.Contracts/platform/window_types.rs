//! Window state, decoration, edge, transparency, backdrop compensation,
//! close/resize/shutdown event args, and dialog button/result enums.

use ferroui_geometry::Size;
use std::cell::Cell;
use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

/// Defines the minimized/maximized state of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowState {
    #[default]
    Normal = 0,
    Minimized = 1,
    Maximized = 2,
    FullScreen = 3,
}

/// The edge or corner of a window that an interactive resize is started from.
// The order of the values matches the one used by GTK; backends rely on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowEdge {
    NorthWest = 0,
    North = 1,
    NorthEast = 2,
    West = 3,
    East = 4,
    SouthWest = 5,
    South = 6,
    SouthEast = 7,
}

/// Determines window decorations (title bar, border, etc) for a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowDecorations {
    /// No decorations.
    None = 0,
    /// Window border without titlebar.
    BorderOnly = 1,
    /// Fully decorated (default).
    Full = 2,
}

/// Determines the startup location of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowStartupLocation {
    /// The startup location is defined by the position property.
    #[default]
    Manual = 0,
    /// The startup location is the center of the screen.
    CenterScreen = 1,
    /// The startup location is the center of the owner window.
    CenterOwner = 2,
}

/// Specifies the reason for a window resize.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowResizeReason {
    #[default]
    Unspecified = 0,
    User = 1,
    Application = 2,
    Layout = 3,
    DpiChange = 4,
}

/// Provides data for the window resized event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowResizedEventArgs {
    client_size: Size,
    reason: WindowResizeReason,
}

impl WindowResizedEventArgs {
    pub fn new(client_size: Size, reason: WindowResizeReason) -> Self {
        Self { client_size, reason }
    }

    pub fn client_size(&self) -> Size {
        self.client_size
    }

    pub fn reason(&self) -> WindowResizeReason {
        self.reason
    }
}

/// Specifies the reason that a window was closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WindowCloseReason {
    #[default]
    Undefined = 0,
    WindowClosing = 1,
    OwnerWindowClosing = 2,
    ApplicationShutdown = 3,
    OSShutdown = 4,
}

/// Provides data for the window closing event.
#[derive(Clone, Debug)]
pub struct WindowClosingEventArgs {
    cancel: Rc<Cell<bool>>,
    close_reason: WindowCloseReason,
    is_programmatic: bool,
}

impl PartialEq for WindowClosingEventArgs {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.cancel, &other.cancel)
    }
}

impl WindowClosingEventArgs {
    pub fn new(reason: WindowCloseReason, is_programmatic: bool) -> Self {
        Self { cancel: Rc::new(Cell::new(false)), close_reason: reason, is_programmatic }
    }

    pub fn cancel(&self) -> bool {
        self.cancel.get()
    }

    pub fn set_cancel(&self, value: bool) {
        self.cancel.set(value);
    }

    pub fn close_reason(&self) -> WindowCloseReason {
        self.close_reason
    }

    pub fn is_programmatic(&self) -> bool {
        self.is_programmatic
    }
}

/// A transparency level a window can be asked to render with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowTransparencyLevel {
    value: &'static str,
}

impl WindowTransparencyLevel {
    const fn new(value: &'static str) -> Self {
        Self { value }
    }

    pub const fn none() -> Self {
        Self::new("None")
    }

    pub const fn transparent() -> Self {
        Self::new("Transparent")
    }

    pub const fn blur() -> Self {
        Self::new("Blur")
    }

    pub const fn acrylic_blur() -> Self {
        Self::new("AcrylicBlur")
    }

    pub const fn mica() -> Self {
        Self::new("Mica")
    }
}

impl fmt::Display for WindowTransparencyLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.value)
    }
}

/// A read-only list of transparency levels, in order of preference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowTransparencyLevelCollection {
    list: Vec<WindowTransparencyLevel>,
}

ferroui_system::styled_value!(shared WindowTransparencyLevelCollection);

impl WindowTransparencyLevelCollection {
    pub fn new(list: impl Into<Vec<WindowTransparencyLevel>>) -> Self {
        Self { list: list.into() }
    }
}

impl Deref for WindowTransparencyLevelCollection {
    type Target = [WindowTransparencyLevel];

    fn deref(&self) -> &[WindowTransparencyLevel] {
        &self.list
    }
}

impl<'a> IntoIterator for &'a WindowTransparencyLevelCollection {
    type Item = &'a WindowTransparencyLevel;
    type IntoIter = std::slice::Iter<'a, WindowTransparencyLevel>;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

/// The opacity compensation a platform needs for each transparency level in
/// order for acrylic materials to look the way they are defined.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcrylicPlatformCompensationLevels {
    transparent_level: f64,
    blur_level: f64,
    acrylic_blur_level: f64,
}

impl AcrylicPlatformCompensationLevels {
    pub const fn new(transparent: f64, blurred: f64, acrylic: f64) -> Self {
        Self { transparent_level: transparent, blur_level: blurred, acrylic_blur_level: acrylic }
    }

    pub const fn transparent_level(&self) -> f64 {
        self.transparent_level
    }

    pub const fn blur_level(&self) -> f64 {
        self.blur_level
    }

    pub const fn acrylic_blur_level(&self) -> f64 {
        self.acrylic_blur_level
    }
}

/// Provides data for the shutdown requested event of an application lifetime.
#[derive(Clone, Debug, Default)]
pub struct ShutdownRequestedEventArgs {
    cancel: Cell<bool>,
    is_os_shutdown: bool,
    will_exit_main_loop: Cell<bool>,
}

impl ShutdownRequestedEventArgs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_is_os_shutdown(is_os_shutdown: bool) -> Self {
        Self { is_os_shutdown, ..Self::default() }
    }

    pub fn cancel(&self) -> bool {
        self.cancel.get()
    }

    pub fn set_cancel(&self, value: bool) {
        self.cancel.set(value);
    }

    pub fn is_os_shutdown(&self) -> bool {
        self.is_os_shutdown
    }

    pub fn will_exit_main_loop(&self) -> bool {
        self.will_exit_main_loop.get()
    }

    pub fn set_will_exit_main_loop(&self, value: bool) {
        self.will_exit_main_loop.set(value);
    }
}

/// Identifies a button on a content/platform alert dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContentDialogButton {
    #[default]
    None = 0,
    Primary = 1,
    Secondary = 2,
    Close = 3,
}

/// How a content/platform alert dialog was closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContentDialogResult {
    #[default]
    None = 0,
    Primary = 1,
    Secondary = 2,
}
