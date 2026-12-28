//! NDA-Free Closed-Console Partner Service Provider Interface (Issue #1731, Epic E9.3).
//!
//! Enables licensed PlayStation 5 (AGC / DualSense) and Nintendo Switch / Switch 2 (NVN / Joy-Con)
//! console studios to plug proprietary console SDK backends directly into FerroUI + ProGPU without
//! forking or modifying any open-source crate:
//! - [`IConsoleRhiPartner`]: Rust counterpart to ProGPU's C `progpu_rhi_custom` vtable.
//! - [`IConsolePlatformServices`]: console lifecycle, safe-area insets, user attribution, OSK,
//!   and 4-channel/adaptive-trigger haptics boundary.
//! - [`MockPartnerBackend`] & [`run_partner_spi_conformance_suite`]: automated black-box
//!   conformance test suite operating strictly across the public SPI traits.

pub mod conformance;
pub mod spi;

pub use conformance::{
    run_partner_spi_conformance_suite, MockPartnerBackend, PartnerConformanceReport,
};
pub use spi::{
    ConsoleRhiCapabilities, ConsoleRhiFrameSubmission, ConsoleTargetKind,
    IConsolePlatformServices, IConsoleRhiPartner, PartnerOskRequest, PartnerSpiError,
    PartnerUserSlotInfo, PARTNER_SPI_ABI_VERSION,
};
