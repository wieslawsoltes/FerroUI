//! The options of the DRM output (the port of `DrmOutputOptions.cs`).

use crate::DrmConnectorType;
use ferroui_geometry::{PixelSize, SurfaceOrientation};
use ferroui_graphics_contracts::Color;

/// Visibility and lifecycle policy for the DRM/KMS hardware cursor plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HardwareCursorPolicy {
    /// Enable the hardware cursor plane when available, showing it automatically on the first
    /// pointer event and hiding it while touch input is active.
    #[default]
    Auto,
    /// Always keep the hardware cursor plane visible (even on touch input).
    AlwaysVisible,
    /// Hide the hardware cursor whenever a touch event arrives and re-show it on mouse movement
    /// (ideal for hybrid touch/mouse industrial HMIs and automotive displays).
    AutoHideOnTouch,
    /// Disable the hardware cursor plane completely (for pure touch-only kiosks).
    Disabled,
}

/// DRM Output Options
#[derive(Clone, Debug, PartialEq)]
pub struct DrmOutputOptions {
    /// Scaling factor.
    /// Default: 1.0
    pub scaling: f64,

    /// The orientation of the screen relative to the frame buffer memory orientation
    /// Default: Normal
    pub orientation: SurfaceOrientation,

    /// If true an two cycle buffer swapping is processed at init.
    /// Default: True
    pub enable_initial_buffer_swapping: bool,

    /// Color for [`enable_initial_buffer_swapping`](Self::enable_initial_buffer_swapping)
    /// Default: R0 G0 B0 A0
    pub initial_buffer_swapping_color: Color,

    /// Specifies the video mode with which the DrmOutput should be created, if it is not found it will fallback to the preferred mode.
    /// If null, the preferred mode will be used.
    pub video_mode: Option<PixelSize>,

    /// Specifies whether our connector is HDMI-A, DVI, DisplayPort, etc.
    /// If null, the preferred connector will be used.
    pub connector_type: Option<DrmConnectorType>,

    /// Specifies the connector type ID used with [`connector_type`](Self::connector_type).
    /// If null, the preferred connector type ID will be used.
    pub connector_type_id: Option<u32>,
    /// Enables partial presentation where EGL supports it, rotated outputs included: a frame
    /// repaints what changed in its buffer and is presented with the region that changed
    /// (upstream 070c3be990). `None`, the default, lets the platform decide (currently: off).
    pub use_partial_presentation: Option<bool>,
    /// Controls DRM/KMS atomic modesetting (`DRM_CLIENT_CAP_ATOMIC`).
    /// - `None` (default): automatically negotiate atomic modesetting and fall back cleanly to
    ///   legacy KMS (`drmModeSetCrtc` / `drmModePageFlip`) if the driver does not support it.
    /// - `Some(true)`: prefer atomic modesetting (still falls back if unsupported unless strict).
    /// - `Some(false)`: force legacy KMS presentation.
    pub use_atomic_modesetting: Option<bool>,
    /// Enables the DRM/KMS hardware cursor plane when exposed by the driver.
    /// Default: `true`.
    pub enable_hardware_cursor: bool,
    /// Cursor visibility policy for embedded kiosks, HMIs, and desktop shells.
    /// Default: [`HardwareCursorPolicy::Auto`].
    pub cursor_policy: HardwareCursorPolicy,
    /// Requests Variable Refresh Rate (`VRR_ENABLED`) on atomic CRTCs when supported by the panel.
    /// Default: `false`.
    pub enable_vrr: bool,
    /// Requests asynchronous (tearing/low-latency) page flips (`DRM_MODE_PAGE_FLIP_ASYNC`) when
    /// advertised by the kernel (`DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP` / `DRM_CAP_ASYNC_PAGE_FLIP`).
    /// Default: `false`.
    pub allow_async_flip: bool,
}

impl Default for DrmOutputOptions {
    fn default() -> Self {
        Self {
            scaling: 1.0,
            orientation: SurfaceOrientation::Rotation0,
            enable_initial_buffer_swapping: true,
            initial_buffer_swapping_color: Color::new(0, 0, 0, 0),
            video_mode: None,
            connector_type: None,
            connector_type_id: None,
            use_partial_presentation: None,
            use_atomic_modesetting: None,
            enable_hardware_cursor: true,
            cursor_policy: HardwareCursorPolicy::Auto,
            enable_vrr: false,
            allow_async_flip: false,
        }
    }
}
