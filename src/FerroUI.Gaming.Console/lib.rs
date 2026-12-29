//! Console Certification (Xbox XR) & Accessibility (XAG) Kit for FerroUI (Issue #1731, Epic E8.1).
//!
//! Provides:
//! - [`ConsoleInsetsManager`] implementing [`ferroui_controls::platform::IInsetsManager`] with
//!   TV 90% Title-Safe, 95% Action-Safe, Handheld Compact, and user overscan calibration insets.
//! - Automated XAG WCAG 2.1 contrast auditor ([`audit_xag_contrast`]) and 10-foot minimum text
//!   size auditor ([`audit_xag_text_size`]).
//! - [`ConsoleNarrationBridge`] (`XSpeechSynthesizer` / Narrator TTS queue) and
//!   [`ClosedCaptionOverlayState`] (live STT / subtitle overlay model).
//! - [`ConsoleLifecycleManager`] handling Xbox GDK `Active` / `Constrained` / `Suspended` /
//!   `Terminating` transitions with `< 50 ms` ProGPU cache trim hooks and controller-disconnect
//!   XR pause compliance.

pub mod lifecycle_and_narration;
pub mod safe_area_and_xag;

pub use lifecycle_and_narration::{
    CaptionEntry, ClosedCaptionOverlayState, ConsoleAppState, ConsoleLifecycleManager,
    ConsoleNarrationBridge, ConsoleSuspendReport, NarrationPriority, NarrationUtterance,
};
pub use safe_area_and_xag::{
    audit_xag_contrast, audit_xag_text_size, relative_luminance, ConsoleInsetsManager,
    ConsoleSafeAreaPreset, XagContrastReport, XagTextSizeReport,
};
