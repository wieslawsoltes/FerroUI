//! Reference [`MockPartnerBackend`] and automated black-box conformance test suite verifying
//! partner console SDK adapters strictly through [`IConsoleRhiPartner`] and
//! [`IConsolePlatformServices`] (Issue #1731, Epic E9.3).

use crate::spi::{
    ConsoleRhiCapabilities, ConsoleRhiFrameSubmission, ConsoleTargetKind,
    IConsolePlatformServices, IConsoleRhiPartner, PartnerOskRequest, PartnerSpiError,
    PartnerUserSlotInfo, PARTNER_SPI_ABI_VERSION,
};
use ferroui_gaming_console::{ConsoleAppState, ConsoleSafeAreaPreset};
use ferroui_gaming_input::{AdaptiveTriggerEffect, ControllerGlyphFamily, HapticMotorCommand};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Summary emitted by [`run_partner_spi_conformance_suite`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerConformanceReport {
    pub backend_name: String,
    pub checks_passed: u32,
    pub checks_failed: u32,
    pub suspend_trim_us: u64,
    pub shader_manifest_bytes: usize,
}

impl PartnerConformanceReport {
    pub const fn passed(&self) -> bool {
        self.checks_failed == 0 && self.checks_passed > 0
    }
}

/// Reference mock partner console backend exercising every public SPI contract with zero NDA SDKs.
#[derive(Clone, Debug)]
pub struct MockPartnerBackend {
    name: &'static str,
    caps: ConsoleRhiCapabilities,
    app_state: ConsoleAppState,
    safe_area: ConsoleSafeAreaPreset,
    glyph_family: ControllerGlyphFamily,
    memory_budget_bytes: u64,
    transient_cache_bytes: u64,
    recorded_frames: u64,
    haptic_dispatches: u64,
    trigger_profile_dispatches: u64,
}

impl MockPartnerBackend {
    pub fn new_partner_profile(
        name: &'static str,
        target_kind: ConsoleTargetKind,
        glyph_family: ControllerGlyphFamily,
    ) -> Self {
        Self {
            name,
            caps: ConsoleRhiCapabilities {
                spi_abi_version: PARTNER_SPI_ABI_VERSION,
                target_kind,
                supports_inline_command_buffer: true,
                supports_hdr16f_scrgb: true,
                supports_hdr10_pq: true,
                supports_reactive_mask_mrt: true,
                supports_offline_shader_cache_export: true,
                max_vram_budget_bytes: 512 * 1024 * 1024,
            },
            app_state: ConsoleAppState::Active,
            safe_area: ConsoleSafeAreaPreset::TitleSafe90,
            glyph_family,
            memory_budget_bytes: 256 * 1024 * 1024,
            transient_cache_bytes: 16 * 1024 * 1024,
            recorded_frames: 0,
            haptic_dispatches: 0,
            trigger_profile_dispatches: 0,
        }
    }

    pub const fn recorded_frames(&self) -> u64 {
        self.recorded_frames
    }
}

impl IConsoleRhiPartner for MockPartnerBackend {
    fn capabilities(&self) -> ConsoleRhiCapabilities {
        self.caps
    }

    fn set_memory_budget(&mut self, max_bytes: u64) -> Result<(), PartnerSpiError> {
        if max_bytes == 0 || max_bytes > self.caps.max_vram_budget_bytes {
            return Err(PartnerSpiError::BudgetExceeded {
                requested: max_bytes,
                limit: self.caps.max_vram_budget_bytes,
            });
        }
        self.memory_budget_bytes = max_bytes;
        Ok(())
    }

    fn record_inline_frame(&mut self, submission: &ConsoleRhiFrameSubmission) -> Result<(), PartnerSpiError> {
        if self.app_state == ConsoleAppState::Suspended {
            return Err(PartnerSpiError::Suspended);
        }
        if submission.width_px == 0 || submission.height_px == 0 {
            return Err(PartnerSpiError::InvalidDimensions);
        }
        if submission.host_command_buffer_handle == 0 || submission.host_color_target_handle == 0 {
            return Err(PartnerSpiError::NullHostHandle);
        }
        self.recorded_frames = self.recorded_frames.saturating_add(1);
        Ok(())
    }

    fn trim_for_suspend(&mut self) -> Result<u64, PartnerSpiError> {
        let trimmed = self.transient_cache_bytes;
        self.transient_cache_bytes = 0;
        Ok(trimmed)
    }

    fn export_shader_cache_manifest(&self) -> Result<Vec<u8>, PartnerSpiError> {
        Ok(format!(
            "{{\"abi\":{},\"backend\":\"{}\",\"pso_count\":64}}",
            self.caps.spi_abi_version, self.name
        )
        .into_bytes())
    }
}

impl IConsolePlatformServices for MockPartnerBackend {
    fn backend_name(&self) -> &'static str {
        self.name
    }

    fn app_state(&self) -> ConsoleAppState {
        self.app_state
    }

    fn safe_area_preset(&self) -> ConsoleSafeAreaPreset {
        self.safe_area
    }

    fn active_users(&self) -> Vec<PartnerUserSlotInfo> {
        vec![PartnerUserSlotInfo {
            player_index: 0,
            platform_user_id: 1001,
            display_name: "PartnerPlayer1".into(),
            preferred_glyph_family: self.glyph_family,
        }]
    }

    fn dispatch_haptics(&mut self, _player_index: u8, _command: HapticMotorCommand) -> Result<(), PartnerSpiError> {
        self.haptic_dispatches = self.haptic_dispatches.saturating_add(1);
        Ok(())
    }

    fn dispatch_adaptive_triggers(
        &mut self,
        _player_index: u8,
        _left: AdaptiveTriggerEffect,
        _right: AdaptiveTriggerEffect,
    ) -> Result<(), PartnerSpiError> {
        self.trigger_profile_dispatches = self.trigger_profile_dispatches.saturating_add(1);
        Ok(())
    }

    fn request_virtual_keyboard(&mut self, req: &PartnerOskRequest) -> Result<String, PartnerSpiError> {
        let accepted: String = req
            .initial_text
            .chars()
            .take(req.max_length.max(1) as usize)
            .collect();
        Ok(accepted)
    }
}

/// Runs the full black-box conformance test suite strictly across the public Partner SPI boundary.
pub fn run_partner_spi_conformance_suite<B>(backend: &mut B) -> Result<PartnerConformanceReport, String>
where
    B: IConsoleRhiPartner + IConsolePlatformServices + ?Sized,
{
    let mut passed = 0u32;
    let mut failed = 0u32;

    let caps = backend.capabilities();
    if caps.spi_abi_version == PARTNER_SPI_ABI_VERSION && caps.supports_inline_command_buffer {
        passed += 1;
    } else {
        failed += 1;
    }

    // Reject zero dimensions & null handles fail-closed.
    let bad_dims = ConsoleRhiFrameSubmission {
        frame_index: 1,
        width_px: 0,
        height_px: 2160,
        hdr_enabled: true,
        preserve_existing_scene: true,
        host_command_buffer_handle: 0x100,
        host_color_target_handle: 0x200,
    };
    if backend.record_inline_frame(&bad_dims) == Err(PartnerSpiError::InvalidDimensions) {
        passed += 1;
    } else {
        failed += 1;
    }

    let null_cmd = ConsoleRhiFrameSubmission {
        width_px: 3840,
        host_command_buffer_handle: 0,
        ..bad_dims
    };
    if backend.record_inline_frame(&null_cmd) == Err(PartnerSpiError::NullHostHandle) {
        passed += 1;
    } else {
        failed += 1;
    }

    // Valid 4K120 HDR inline frame must succeed.
    let valid_frame = ConsoleRhiFrameSubmission {
        frame_index: 2,
        width_px: 3840,
        height_px: 2160,
        hdr_enabled: true,
        preserve_existing_scene: true,
        host_command_buffer_handle: 0x1000,
        host_color_target_handle: 0x2000,
    };
    if backend.record_inline_frame(&valid_frame).is_ok() {
        passed += 1;
    } else {
        failed += 1;
    }

    // Memory budget enforcement + < 50 ms suspend trim.
    let budget_ok = backend.set_memory_budget(caps.max_vram_budget_bytes / 2).is_ok()
        && backend.set_memory_budget(caps.max_vram_budget_bytes.saturating_add(1)).is_err();
    if budget_ok {
        passed += 1;
    } else {
        failed += 1;
    }

    let t0 = Instant::now();
    let trim_ok = backend.trim_for_suspend().is_ok();
    let trim_us = t0.elapsed().as_micros() as u64;
    if trim_ok && trim_us < 50_000 {
        passed += 1;
    } else {
        failed += 1;
    }

    // Deterministic offline shader cache manifest export.
    let manifest_len = match backend.export_shader_cache_manifest() {
        Ok(bytes) if !bytes.is_empty() => {
            passed += 1;
            bytes.len()
        }
        _ => {
            failed += 1;
            0
        }
    };

    // Platform services: users, haptics, adaptive triggers, OSK.
    let users = backend.active_users();
    let haptics_ok = backend
        .dispatch_haptics(
            0,
            HapticMotorCommand {
                low_frequency: 0.4,
                high_frequency: 0.2,
                left_trigger_impulse: 0.6,
                right_trigger_impulse: 0.6,
                duration_ms: 50,
            },
        )
        .is_ok();
    let triggers_ok = backend
        .dispatch_adaptive_triggers(
            0,
            AdaptiveTriggerEffect::Weapon {
                start: 0.3,
                end: 0.7,
                strength: 0.8,
            },
            AdaptiveTriggerEffect::Off,
        )
        .is_ok();
    let osk_ok = backend
        .request_virtual_keyboard(&PartnerOskRequest {
            title: "Player Name".into(),
            initial_text: "FerroUI".into(),
            max_length: 16,
            is_password: false,
        })
        .map(|s| s == "FerroUI")
        .unwrap_or(false);
    if !users.is_empty() && haptics_ok && triggers_ok && osk_ok {
        passed += 1;
    } else {
        failed += 1;
    }

    Ok(PartnerConformanceReport {
        backend_name: backend.backend_name().to_owned(),
        checks_passed: passed,
        checks_failed: failed,
        suspend_trim_us: trim_us,
        shader_manifest_bytes: manifest_len,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partner_spi_conformance_suite_passes_for_both_closed_console_profiles() {
        let mut partner_a = MockPartnerBackend::new_partner_profile(
            "MockPartnerConsoleA",
            ConsoleTargetKind::PartnerConsoleA,
            ControllerGlyphFamily::PlayStation,
        );
        let report_a = run_partner_spi_conformance_suite(&mut partner_a).expect("suite runs");
        assert!(report_a.passed(), "report_a={report_a:?}");
        assert_eq!(report_a.checks_passed, 8);
        assert_eq!(partner_a.recorded_frames(), 1);

        let mut partner_b = MockPartnerBackend::new_partner_profile(
            "MockPartnerConsoleB",
            ConsoleTargetKind::PartnerConsoleB,
            ControllerGlyphFamily::NintendoSwitch,
        );
        let report_b = run_partner_spi_conformance_suite(&mut partner_b).expect("suite runs");
        assert!(report_b.passed(), "report_b={report_b:?}");
        assert_eq!(report_b.checks_passed, 8);
    }
}
