//! Windows & Xbox DXGI HDR swapchain auto-negotiation (Issue #1731, Epic E3.3).
//!
//! Queries display output color capabilities (`IDXGIOutput6::GetDesc1` / Windows Advanced Color /
//! Xbox Series X|S native HDR10) to select `DXGI_FORMAT_R16G16B16A16_FLOAT` with
//! `DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709` (linear scRGB) or
//! `DXGI_FORMAT_R10G10B10A2_UNORM` with `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` (HDR10 PQ),
//! synchronizes `ui_paper_white_nits`, enables VRR `DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING`, and
//! tracks live `WM_DISPLAYCHANGE` SDR<->HDR transitions.

use super::{DXGI_FORMAT, DXGI_SWAP_CHAIN_FLAG};

/// Standard DXGI color space identifiers matching `DXGI_COLOR_SPACE_TYPE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum DxgiColorSpace {
    /// `DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709` — standard 8-bit sRGB / SDR output.
    #[default]
    RgbFullG22NoneP709 = 0,
    /// `DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709` — linear scRGB (`1.0` = 80 nits, `RGBA16Float`).
    RgbFullG10NoneP709 = 1,
    /// `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020` — HDR10 ST.2084 PQ BT.2020 (`RGB10A2Unorm`).
    RgbFullG2084NoneP2020 = 12,
}

impl DxgiColorSpace {
    /// Returns true if this DXGI color space encodes High Dynamic Range content.
    #[inline]
    pub const fn is_hdr(self) -> bool {
        matches!(self, Self::RgbFullG10NoneP709 | Self::RgbFullG2084NoneP2020)
    }

    /// Raw Win32 `DXGI_COLOR_SPACE_TYPE` value.
    #[inline]
    pub const fn raw(self) -> u32 {
        self as u32
    }
}

/// `DXGI_PRESENT_ALLOW_TEARING` flag used with `sync_interval == 0` for VRR / 120 Hz pacing.
pub const DXGI_PRESENT_ALLOW_TEARING_FLAG: u32 = 0x0000_0200;

/// Output display color & VRR capabilities reported by `IDXGIOutput6::GetDesc1()` and
/// Windows DisplayConfig / Xbox display settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DxgiOutputColorCapabilities {
    /// Bits per color channel reported by the output (8 for SDR, 10 or 12 for HDR).
    pub bits_per_color: u32,
    /// Active output desktop color space.
    pub desktop_color_space: DxgiColorSpace,
    /// Display minimum black luminance in nits.
    pub min_luminance_nits: f32,
    /// Display peak luminance in nits.
    pub max_luminance_nits: f32,
    /// Display sustained full-frame peak luminance in nits.
    pub max_full_frame_luminance_nits: f32,
    /// Windows/Xbox system SDR content brightness slider converted to nits (`80..=480`).
    pub sdr_white_level_nits: f32,
    /// True when `IDXGIFactory5::CheckFeatureSupport(DXGI_FEATURE_PRESENT_ALLOW_TEARING)` is true.
    pub allow_tearing_supported: bool,
    /// True on Xbox Series X|S (`d3d12_x`) where HDR10 `RGB10A2_UNORM` PQ is preferred natively.
    pub is_xbox_console: bool,
    /// Reported panel refresh rate in Hz (e.g., 60, 120, 144, 240).
    pub refresh_rate_hz: u32,
}

impl Default for DxgiOutputColorCapabilities {
    fn default() -> Self {
        Self {
            bits_per_color: 8,
            desktop_color_space: DxgiColorSpace::RgbFullG22NoneP709,
            min_luminance_nits: 0.05,
            max_luminance_nits: 250.0,
            max_full_frame_luminance_nits: 250.0,
            sdr_white_level_nits: 200.0,
            allow_tearing_supported: false,
            is_xbox_console: false,
            refresh_rate_hz: 60,
        }
    }
}

impl DxgiOutputColorCapabilities {
    /// Returns true if the display is actively configured in Windows Advanced Color / Xbox HDR.
    pub fn is_hdr_active(&self) -> bool {
        self.desktop_color_space.is_hdr() && self.bits_per_color >= 10 && self.max_luminance_nits > 300.0
    }

    /// Sanitizes and clamps system SDR white level to a readable UI paper-white nit range.
    pub fn effective_paper_white_nits(&self) -> f32 {
        if !self.sdr_white_level_nits.is_finite() || self.sdr_white_level_nits < 80.0 {
            200.0
        } else {
            self.sdr_white_level_nits.clamp(80.0, 1000.0)
        }
    }
}

/// Application preference for DXGI swapchain HDR negotiation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HdrSwapchainPreference {
    /// Negotiate scRGB (`RGBA16Float`) on Windows Desktop HDR, HDR10 (`RGB10A2Unorm`) on Xbox HDR,
    /// and `BGRA8Unorm` on SDR displays.
    #[default]
    Auto,
    /// Force 8-bit SDR (`BGRA8Unorm`) even on an HDR display.
    ForceSdr,
    /// Prefer 16-bit linear scRGB (`RGBA16Float`, `G10_NONE_P709`) whenever HDR is active.
    PreferScRgb16Float,
    /// Prefer 10-bit HDR10 PQ (`RGB10A2Unorm`, `G2084_NONE_P2020`) whenever HDR is active.
    PreferHdr10Pq,
}

/// Concrete DXGI swapchain configuration produced by [`negotiate_hdr_swapchain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NegotiatedSwapchainConfig {
    /// DXGI back-buffer pixel format (`BGRA8`, `RGBA16Float`, or `RGB10A2Unorm`).
    pub dxgi_format: DXGI_FORMAT,
    /// DXGI swapchain color space to apply via `IDXGISwapChain3::SetColorSpace1`.
    pub color_space: DxgiColorSpace,
    /// Whether HDR output is active for this swapchain.
    pub is_hdr: bool,
    /// Recommended back-buffer count (3 for 120 Hz / VRR gaming, 2 for standard 60 Hz).
    pub buffer_count: u32,
    /// Combined `DXGI_SWAP_CHAIN_FLAG` bits (includes `ALLOW_TEARING` when VRR is enabled).
    pub swapchain_flags: u32,
    /// `Present1` sync interval (`0` when VRR/tearing is active, `1` for VSync).
    pub sync_interval: u32,
    /// `Present1` flags (`DXGI_PRESENT_ALLOW_TEARING_FLAG` when tearing is active).
    pub present_flags: u32,
    /// Synchronized UI paper-white luminance in nits for ProGPU HDR compositing.
    pub paper_white_nits: f32,
    /// Display peak luminance in nits.
    pub max_luminance_nits: f32,
    /// Display black floor in nits.
    pub min_luminance_nits: f32,
}

/// Negotiates DXGI swapchain format, color space, tearing/VRR flags, and paper-white nits
/// from display capabilities and host preference.
pub fn negotiate_hdr_swapchain(
    caps: &DxgiOutputColorCapabilities,
    preference: HdrSwapchainPreference,
    enable_vrr_tearing: bool,
) -> NegotiatedSwapchainConfig {
    let hdr_active = caps.is_hdr_active() && preference != HdrSwapchainPreference::ForceSdr;
    let (dxgi_format, color_space) = if hdr_active {
        let use_hdr10 = match preference {
            HdrSwapchainPreference::PreferHdr10Pq => true,
            HdrSwapchainPreference::PreferScRgb16Float => false,
            HdrSwapchainPreference::Auto => {
                caps.is_xbox_console || caps.desktop_color_space == DxgiColorSpace::RgbFullG2084NoneP2020
            }
            HdrSwapchainPreference::ForceSdr => false,
        };
        if use_hdr10 {
            (DXGI_FORMAT::DXGI_FORMAT_R10G10B10A2_UNORM, DxgiColorSpace::RgbFullG2084NoneP2020)
        } else {
            (DXGI_FORMAT::DXGI_FORMAT_R16G16B16A16_FLOAT, DxgiColorSpace::RgbFullG10NoneP709)
        }
    } else {
        (DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM, DxgiColorSpace::RgbFullG22NoneP709)
    };

    let allow_tearing = enable_vrr_tearing && caps.allow_tearing_supported && !caps.is_xbox_console;
    let swapchain_flags = if allow_tearing {
        DXGI_SWAP_CHAIN_FLAG::DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32
    } else {
        0
    };
    let buffer_count = if caps.refresh_rate_hz >= 120 || allow_tearing || caps.is_xbox_console {
        3
    } else {
        2
    };
    let (sync_interval, present_flags) = if allow_tearing {
        (0, DXGI_PRESENT_ALLOW_TEARING_FLAG)
    } else {
        (1, 0)
    };
    let max_luminance_nits = if caps.max_luminance_nits.is_finite() && caps.max_luminance_nits >= 80.0 {
        caps.max_luminance_nits.clamp(80.0, 10_000.0)
    } else if hdr_active {
        1000.0
    } else {
        250.0
    };
    let min_luminance_nits = if caps.min_luminance_nits.is_finite() && caps.min_luminance_nits >= 0.0 {
        caps.min_luminance_nits.min(max_luminance_nits * 0.5)
    } else {
        0.005
    };

    NegotiatedSwapchainConfig {
        dxgi_format,
        color_space,
        is_hdr: hdr_active,
        buffer_count,
        swapchain_flags,
        sync_interval,
        present_flags,
        paper_white_nits: caps.effective_paper_white_nits(),
        max_luminance_nits,
        min_luminance_nits,
    }
}

/// Action required after a `WM_DISPLAYCHANGE` or monitor-move event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayChangeAction {
    /// Existing swapchain and HDR uniforms remain valid.
    NoChange,
    /// Only `paper_white_nits` or peak luminance changed; update ProGPU HDR options without rebuilding.
    UpdateHdrUniformsOnly,
    /// Back-buffer pixel format, color space, or VRR flags changed; recreate/reconfigure swapchain.
    RecreateSwapchain,
}

/// Tracks live monitor SDR<->HDR transitions and paper-white calibration updates across
/// `WM_DISPLAYCHANGE` / `WM_MOVE` events.
#[derive(Clone, Copy, Debug)]
pub struct DisplayHdrStateTracker {
    preference: HdrSwapchainPreference,
    enable_vrr_tearing: bool,
    active: NegotiatedSwapchainConfig,
}

impl DisplayHdrStateTracker {
    /// Initializes the tracker from initial output capabilities.
    pub fn new(
        initial_caps: &DxgiOutputColorCapabilities,
        preference: HdrSwapchainPreference,
        enable_vrr_tearing: bool,
    ) -> Self {
        let active = negotiate_hdr_swapchain(initial_caps, preference, enable_vrr_tearing);
        Self { preference, enable_vrr_tearing, active }
    }

    /// Returns the currently active negotiated swapchain configuration.
    pub const fn active_config(&self) -> NegotiatedSwapchainConfig {
        self.active
    }

    /// Processes a display capability refresh (e.g. from `WM_DISPLAYCHANGE`) and classifies
    /// whether the swapchain must be rebuilt or only HDR uniforms updated.
    pub fn on_display_change(&mut self, new_caps: &DxgiOutputColorCapabilities) -> DisplayChangeAction {
        let next = negotiate_hdr_swapchain(new_caps, self.preference, self.enable_vrr_tearing);
        let prev = self.active;
        self.active = next;
        if prev.dxgi_format != next.dxgi_format
            || prev.color_space != next.color_space
            || prev.swapchain_flags != next.swapchain_flags
            || prev.buffer_count != next.buffer_count
        {
            DisplayChangeAction::RecreateSwapchain
        } else if (prev.paper_white_nits - next.paper_white_nits).abs() > 0.5
            || (prev.max_luminance_nits - next.max_luminance_nits).abs() > 0.5
            || (prev.min_luminance_nits - next.min_luminance_nits).abs() > 0.001
        {
            DisplayChangeAction::UpdateHdrUniformsOnly
        } else {
            DisplayChangeAction::NoChange
        }
    }
}

/// `IDXGISwapChain3::SetColorSpace1` vtable slot index (38 on `IDXGISwapChain3`).
pub const IDXGI_SWAP_CHAIN3_SET_COLOR_SPACE1_SLOT: usize = 38;

/// Invokes `IDXGISwapChain3::SetColorSpace1(color_space)` on a live Win32 swapchain pointer.
///
/// # Safety
/// `swap_chain3` must be a valid `IDXGISwapChain3` COM pointer obtained via `QueryInterface`
/// with `IDXGI_SWAP_CHAIN3_GUID`.
#[cfg(windows)]
pub unsafe fn set_swapchain3_color_space(
    swap_chain3: *mut std::ffi::c_void,
    color_space: DxgiColorSpace,
) -> i32 {
    if swap_chain3.is_null() {
        return -2147024809; // E_INVALIDARG
    }
    type SetColorSpace1Fn = unsafe extern "system" fn(*mut std::ffi::c_void, u32) -> i32;
    unsafe {
        let vtable = *(swap_chain3 as *const *const usize);
        let func: SetColorSpace1Fn =
            std::mem::transmute(*vtable.add(IDXGI_SWAP_CHAIN3_SET_COLOR_SPACE1_SLOT));
        func(swap_chain3, color_space.raw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_sdr_by_default() {
        let caps = DxgiOutputColorCapabilities::default();
        let cfg = negotiate_hdr_swapchain(&caps, HdrSwapchainPreference::Auto, false);
        assert!(!cfg.is_hdr);
        assert_eq!(cfg.dxgi_format, DXGI_FORMAT::DXGI_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(cfg.color_space, DxgiColorSpace::RgbFullG22NoneP709);
        assert_eq!(cfg.buffer_count, 2);
        assert_eq!(cfg.sync_interval, 1);
        assert_eq!(cfg.present_flags, 0);
    }

    #[test]
    fn negotiates_windows_desktop_scrgb_and_vrr() {
        let caps = DxgiOutputColorCapabilities {
            bits_per_color: 10,
            desktop_color_space: DxgiColorSpace::RgbFullG10NoneP709,
            min_luminance_nits: 0.005,
            max_luminance_nits: 1000.0,
            max_full_frame_luminance_nits: 600.0,
            sdr_white_level_nits: 240.0,
            allow_tearing_supported: true,
            is_xbox_console: false,
            refresh_rate_hz: 120,
        };
        let cfg = negotiate_hdr_swapchain(&caps, HdrSwapchainPreference::Auto, true);
        assert!(cfg.is_hdr);
        assert_eq!(cfg.dxgi_format, DXGI_FORMAT::DXGI_FORMAT_R16G16B16A16_FLOAT);
        assert_eq!(cfg.color_space, DxgiColorSpace::RgbFullG10NoneP709);
        assert_eq!(DxgiColorSpace::RgbFullG22NoneP709.raw(), 0);
        assert_eq!(DxgiColorSpace::RgbFullG10NoneP709.raw(), 1);
        assert_eq!(DxgiColorSpace::RgbFullG2084NoneP2020.raw(), 12);
        assert_eq!(cfg.buffer_count, 3);
        assert_eq!(cfg.sync_interval, 0);
        assert_eq!(cfg.present_flags, DXGI_PRESENT_ALLOW_TEARING_FLAG);
        assert_eq!(cfg.paper_white_nits, 240.0);
    }

    #[test]
    fn negotiates_xbox_hdr10_pq_10bit() {
        let caps = DxgiOutputColorCapabilities {
            bits_per_color: 10,
            desktop_color_space: DxgiColorSpace::RgbFullG2084NoneP2020,
            min_luminance_nits: 0.001,
            max_luminance_nits: 1200.0,
            max_full_frame_luminance_nits: 800.0,
            sdr_white_level_nits: 200.0,
            allow_tearing_supported: true,
            is_xbox_console: true,
            refresh_rate_hz: 120,
        };
        let cfg = negotiate_hdr_swapchain(&caps, HdrSwapchainPreference::Auto, true);
        assert!(cfg.is_hdr);
        assert_eq!(cfg.dxgi_format, DXGI_FORMAT::DXGI_FORMAT_R10G10B10A2_UNORM);
        assert_eq!(cfg.color_space, DxgiColorSpace::RgbFullG2084NoneP2020);
        assert_eq!(cfg.buffer_count, 3);
        // Xbox PresentX manages frame pacing directly without WDDM ALLOW_TEARING.
        assert_eq!(cfg.swapchain_flags, 0);
        assert_eq!(cfg.sync_interval, 1);
    }

    #[test]
    fn display_change_tracker_classifies_transitions() {
        let sdr = DxgiOutputColorCapabilities::default();
        let mut tracker = DisplayHdrStateTracker::new(&sdr, HdrSwapchainPreference::Auto, true);
        assert_eq!(tracker.on_display_change(&sdr), DisplayChangeAction::NoChange);

        let mut hdr = DxgiOutputColorCapabilities {
            bits_per_color: 10,
            desktop_color_space: DxgiColorSpace::RgbFullG10NoneP709,
            max_luminance_nits: 1000.0,
            sdr_white_level_nits: 200.0,
            ..sdr
        };
        assert_eq!(tracker.on_display_change(&hdr), DisplayChangeAction::RecreateSwapchain);
        assert!(tracker.active_config().is_hdr);

        hdr.sdr_white_level_nits = 280.0;
        assert_eq!(tracker.on_display_change(&hdr), DisplayChangeAction::UpdateHdrUniformsOnly);
        assert_eq!(tracker.active_config().paper_white_nits, 280.0);

        assert_eq!(tracker.on_display_change(&sdr), DisplayChangeAction::RecreateSwapchain);
        assert!(!tracker.active_config().is_hdr);
    }
}
