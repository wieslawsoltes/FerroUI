//! Pure system backdrop data types shared between windowing backends and composition.

use ferroui_rendering_contracts::media::Color;

/// The theme of a system backdrop (WinUI `SystemBackdropTheme`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SystemBackdropTheme {
    /// The theme of the platform.
    #[default]
    Default = 0,
    Light = 1,
    Dark = 2,
}

/// The state of a system backdrop controller (WinUI `SystemBackdropState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SystemBackdropState {
    /// The material is drawn.
    Active = 0,
    /// The fallback colour is drawn.
    Fallback = 1,
    /// Nothing is drawn (the controller has no target, or is closed).
    #[default]
    Hidden = 2,
}

/// The kind of Mica (WinUI `MicaKind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MicaKind {
    /// The material of a window's background.
    #[default]
    Base = 0,
    /// The material of a tabbed window's title bar, more tinted with the
    /// wallpaper.
    BaseAlt = 1,
}

/// The kind of desktop acrylic (WinUI `DesktopAcrylicKind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DesktopAcrylicKind {
    /// The platform's default (`Base`).
    #[default]
    Default = 0,
    Base = 1,
    /// A more transparent acrylic.
    Thin = 2,
}

/// The material a platform draws behind a window (a FerroUI addition: what
/// a controller asks of its target).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlatformSystemBackdropKind {
    Mica(MicaKind),
    DesktopAcrylic(DesktopAcrylicKind),
}

/// A system backdrop as the platform is asked to draw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformSystemBackdrop {
    pub kind: PlatformSystemBackdropKind,
    /// `Light` or `Dark` (never `Default`).
    pub theme: SystemBackdropTheme,
    pub tint_color: Color,
    pub tint_opacity: f32,
    pub luminosity_opacity: f32,
    pub fallback_color: Color,
}

/// How a target can show a system backdrop (a FerroUI addition).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemBackdropSupport {
    /// The platform draws the material itself.
    Native,
    /// The platform blurs what is behind the transparent window: the
    /// compositor draws the tint and the luminosity of the material over it.
    BlurBehind,
    /// The target is in a window (an element of the window, such as the
    /// presenter of a menu in a popup of the window): the compositor draws
    /// the material as in-app acrylic of what is behind the target.
    InApp,
    /// The material cannot be drawn: the fallback colour is shown.
    None,
}
