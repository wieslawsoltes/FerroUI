//! Xbox GDK `Constrained` / `Suspended` / `Resumed` lifecycle manager, TTS narration bridge
//! (`XSpeechSynthesizer` / Windows Narrator), and XAG Closed-Caption / STT chat overlay state.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Instant;

/// Console OS application execution state (`RegisterAppStateChangeNotification` /
/// `RegisterAppConstrainedChangeNotification`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ConsoleAppState {
    /// Foreground full-resource mode (normal gameplay and HUD rendering).
    #[default]
    Active = 0,
    /// System Guide / overlay active: audio ducked, gameplay paused, reduced GPU budget.
    Constrained = 1,
    /// Suspended to disk/RAM: GPU submission halted and ProGPU transient caches trimmed (< 50 ms).
    Suspended = 2,
    /// Process termination requested by console OS.
    Terminating = 3,
}

/// Telemetry emitted after executing an Xbox XR suspend trim cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleSuspendReport {
    pub trim_duration_us: u64,
    pub within_50ms_budget: bool,
    pub animations_paused: bool,
    pub gpu_submissions_halted: bool,
    pub bytes_trimmed: u64,
}

/// Manages Xbox GDK lifecycle transitions, controller-disconnect XR pause state, and `< 50 ms`
/// ProGPU memory trim callbacks.
#[derive(Clone, Debug)]
pub struct ConsoleLifecycleManager {
    state: ConsoleAppState,
    animations_paused: bool,
    gpu_submissions_halted: bool,
    active_controller_disconnected: bool,
    suspend_count: u64,
    last_suspend_report: Option<ConsoleSuspendReport>,
}

impl Default for ConsoleLifecycleManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleLifecycleManager {
    pub fn new() -> Self {
        Self {
            state: ConsoleAppState::Active,
            animations_paused: false,
            gpu_submissions_halted: false,
            active_controller_disconnected: false,
            suspend_count: 0,
            last_suspend_report: None,
        }
    }

    pub fn state(&self) -> ConsoleAppState {
        self.state
    }

    pub fn animations_paused(&self) -> bool {
        self.animations_paused
    }

    pub fn gpu_submissions_halted(&self) -> bool {
        self.gpu_submissions_halted
    }

    pub fn should_show_controller_reconnect_modal(&self) -> bool {
        self.active_controller_disconnected && self.state == ConsoleAppState::Active
    }

    pub fn notify_active_controller_connection(&mut self, connected: bool) {
        self.active_controller_disconnected = !connected;
        if !connected {
            self.animations_paused = true;
        } else if self.state == ConsoleAppState::Active {
            self.animations_paused = false;
        }
    }

    /// Transitions into `Constrained` (Xbox Guide open) or back to `Active`.
    pub fn set_constrained(&mut self, constrained: bool) {
        if constrained {
            self.state = ConsoleAppState::Constrained;
            self.animations_paused = true;
            self.gpu_submissions_halted = false;
        } else if self.state == ConsoleAppState::Constrained {
            self.state = ConsoleAppState::Active;
            self.animations_paused = self.active_controller_disconnected;
            self.gpu_submissions_halted = false;
        }
    }

    /// Executes Xbox XR `Suspended` transition, pausing animations, halting GPU submission, and
    /// invoking `trim_progpu_caches` (must complete within `< 50 ms`, Xbox hard suspend limit `< 1 s`).
    pub fn suspend_with_trim<F>(&mut self, trim_progpu_caches: F) -> ConsoleSuspendReport
    where
        F: FnOnce() -> u64,
    {
        let start = Instant::now();
        self.state = ConsoleAppState::Suspended;
        self.animations_paused = true;
        self.gpu_submissions_halted = true;
        let bytes_trimmed = trim_progpu_caches();
        let elapsed_us = start.elapsed().as_micros() as u64;
        let report = ConsoleSuspendReport {
            trim_duration_us: elapsed_us,
            within_50ms_budget: elapsed_us < 50_000,
            animations_paused: self.animations_paused,
            gpu_submissions_halted: self.gpu_submissions_halted,
            bytes_trimmed,
        };
        self.suspend_count = self.suspend_count.saturating_add(1);
        self.last_suspend_report = Some(report);
        report
    }

    /// Resumes from `Suspended` back to `Active` and restores GPU submission.
    pub fn resume(&mut self) {
        if self.state == ConsoleAppState::Suspended {
            self.state = ConsoleAppState::Active;
            self.gpu_submissions_halted = false;
            self.animations_paused = self.active_controller_disconnected;
        }
    }

    pub fn suspend_count(&self) -> u64 {
        self.suspend_count
    }

    pub fn last_suspend_report(&self) -> Option<ConsoleSuspendReport> {
        self.last_suspend_report
    }
}

/// Priority of a screen-narration TTS utterance (`XSpeechSynthesizer` / Windows Narrator).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum NarrationPriority {
    Polite = 0,
    Assertive = 1,
    Interrupt = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrationUtterance {
    pub text: String,
    pub priority: NarrationPriority,
    pub control_role: String,
}

/// Bridges FerroUI `AutomationPeer` focus/announcement updates to Xbox `XSpeechSynthesizer` /
/// Windows Narrator game-menu TTS.
#[derive(Clone, Debug)]
pub struct ConsoleNarrationBridge {
    enabled: bool,
    speech_rate: f32,
    queue: VecDeque<NarrationUtterance>,
    max_queue: usize,
}

impl Default for ConsoleNarrationBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleNarrationBridge {
    pub fn new() -> Self {
        Self {
            enabled: false,
            speech_rate: 1.0,
            queue: VecDeque::new(),
            max_queue: 32,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.queue.clear();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_speech_rate(&mut self, rate: f32) {
        self.speech_rate = if rate.is_finite() { rate.clamp(0.5, 2.5) } else { 1.0 };
    }

    pub fn speech_rate(&self) -> f32 {
        self.speech_rate
    }

    pub fn speak(&mut self, text: impl Into<String>, control_role: impl Into<String>, priority: NarrationPriority) -> bool {
        if !self.enabled {
            return false;
        }
        let text = text.into();
        if text.trim().is_empty() {
            return false;
        }
        if priority == NarrationPriority::Interrupt {
            self.queue.clear();
        }
        while self.queue.len() >= self.max_queue {
            self.queue.pop_front();
        }
        self.queue.push_back(NarrationUtterance {
            text,
            priority,
            control_role: control_role.into(),
        });
        true
    }

    pub fn next_utterance(&mut self) -> Option<NarrationUtterance> {
        self.queue.pop_front()
    }

    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }
}

/// Single subtitle / live Speech-to-Text voice-chat caption entry (XAG 105).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionEntry {
    pub speaker: String,
    pub message: String,
    pub expires_at_ms: u64,
    pub is_live_stt_chat: bool,
}

/// XAG-compliant Closed Caption & Live STT Voice-Chat Overlay state model.
#[derive(Clone, Debug)]
pub struct ClosedCaptionOverlayState {
    pub enabled: bool,
    /// Backdrop opacity clamped to `[0.5, 1.0]` for guaranteed XAG readability over bright 3D scenes.
    pub backdrop_opacity: f32,
    pub max_visible_lines: usize,
    entries: VecDeque<CaptionEntry>,
}

impl Default for ClosedCaptionOverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl ClosedCaptionOverlayState {
    pub fn new() -> Self {
        Self {
            enabled: true,
            backdrop_opacity: 0.80,
            max_visible_lines: 4,
            entries: VecDeque::new(),
        }
    }

    pub fn set_backdrop_opacity(&mut self, opacity: f32) {
        self.backdrop_opacity = if opacity.is_finite() { opacity.clamp(0.5, 1.0) } else { 0.8 };
    }

    pub fn push_caption(&mut self, entry: CaptionEntry) {
        if !self.enabled || entry.message.trim().is_empty() {
            return;
        }
        let cap = self.max_visible_lines.clamp(1, 8);
        while self.entries.len() >= cap {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn expire_at(&mut self, now_ms: u64) {
        self.entries.retain(|e| e.expires_at_ms > now_ms);
    }

    pub fn visible_entries(&self) -> &VecDeque<CaptionEntry> {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspend_constrained_and_controller_disconnect_xr_flow_works() {
        let mut mgr = ConsoleLifecycleManager::new();
        assert_eq!(mgr.state(), ConsoleAppState::Active);

        mgr.set_constrained(true);
        assert_eq!(mgr.state(), ConsoleAppState::Constrained);
        assert!(mgr.animations_paused());

        let report = mgr.suspend_with_trim(|| 12 * 1024 * 1024);
        assert_eq!(mgr.state(), ConsoleAppState::Suspended);
        assert!(report.within_50ms_budget);
        assert!(report.gpu_submissions_halted);
        assert_eq!(report.bytes_trimmed, 12 * 1024 * 1024);

        mgr.resume();
        assert_eq!(mgr.state(), ConsoleAppState::Active);
        assert!(!mgr.gpu_submissions_halted());

        mgr.notify_active_controller_connection(false);
        assert!(mgr.should_show_controller_reconnect_modal());
        assert!(mgr.animations_paused());
    }

    #[test]
    fn narration_and_closed_captions_respect_interrupt_and_expiry() {
        let mut tts = ConsoleNarrationBridge::new();
        tts.set_enabled(true);
        assert!(tts.speak("Play Campaign", "Button", NarrationPriority::Polite));
        assert!(tts.speak("Controller disconnected", "Alert", NarrationPriority::Interrupt));
        assert_eq!(tts.pending_count(), 1);
        assert_eq!(tts.next_utterance().unwrap().text, "Controller disconnected");

        let mut cc = ClosedCaptionOverlayState::new();
        cc.set_backdrop_opacity(0.2);
        assert_eq!(cc.backdrop_opacity, 0.5);
        cc.push_caption(CaptionEntry {
            speaker: "SquadLead".into(),
            message: "Objective alpha secured!".into(),
            expires_at_ms: 5000,
            is_live_stt_chat: true,
        });
        assert_eq!(cc.visible_entries().len(), 1);
        cc.expire_at(5000);
        assert!(cc.visible_entries().is_empty());
    }
}
