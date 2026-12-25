//! Xbox Live `XUser` profile/gamerpic/picker service and Achievement toast host (Epic E8.2).

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Bound `XUserHandle` profile metadata for XAML / MVVM UI binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct XboxUserProfile {
    pub xuser_local_id: u64,
    pub xuid: u64,
    pub gamertag: String,
    pub modern_gamertag_suffix: String,
    pub gamerscore: u32,
    pub is_guest: bool,
    /// Optional RGBA8 gamerpic texture dimensions (`0` when not yet streamed to ProGPU).
    pub gamerpic_size_px: u32,
}

/// Manages signed-in Xbox users, active profile switching, and controller-to-user attribution.
#[derive(Clone, Debug, Default)]
pub struct XboxUserService {
    users: Vec<XboxUserProfile>,
    active_user_id: Option<u64>,
    picker_open: bool,
}

impl XboxUserService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sign_in(&mut self, profile: XboxUserProfile) {
        let id = profile.xuser_local_id;
        if let Some(existing) = self.users.iter_mut().find(|u| u.xuser_local_id == id) {
            *existing = profile;
        } else {
            self.users.push(profile);
        }
        if self.active_user_id.is_none() {
            self.active_user_id = Some(id);
        }
    }

    pub fn sign_out(&mut self, xuser_local_id: u64) -> bool {
        let before = self.users.len();
        self.users.retain(|u| u.xuser_local_id != xuser_local_id);
        if self.active_user_id == Some(xuser_local_id) {
            self.active_user_id = self.users.first().map(|u| u.xuser_local_id);
        }
        self.users.len() != before
    }

    pub fn switch_active_user(&mut self, xuser_local_id: u64) -> bool {
        if self.users.iter().any(|u| u.xuser_local_id == xuser_local_id) {
            self.active_user_id = Some(xuser_local_id);
            true
        } else {
            false
        }
    }

    pub fn active_user(&self) -> Option<&XboxUserProfile> {
        let id = self.active_user_id?;
        self.users.iter().find(|u| u.xuser_local_id == id)
    }

    pub fn signed_in_users(&self) -> &[XboxUserProfile] {
        &self.users
    }

    /// Opens / resolves `XGameUiShowPlayerPickerAsync` modal state.
    pub fn set_player_picker_open(&mut self, open: bool) {
        self.picker_open = open;
    }

    pub fn is_player_picker_open(&self) -> bool {
        self.picker_open
    }
}

/// In-UI Achievement / Gamerscore toast item aligned with simplified Xbox Achievement policies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementToast {
    pub achievement_id: String,
    pub title: String,
    pub description: String,
    pub gamerscore_reward: u32,
    /// Progress percentage clamped to `[0, 100]` (`100` = unlocked).
    pub progress_percent: u8,
    pub is_rare: bool,
}

impl AchievementToast {
    pub fn sanitized(mut self) -> Self {
        self.progress_percent = self.progress_percent.min(100);
        self
    }

    pub const fn is_unlocked(&self) -> bool {
        self.progress_percent >= 100
    }
}

/// Non-intrusive Achievement toast presenter queue with deterministic display timer stepping.
#[derive(Clone, Debug)]
pub struct AchievementToastHost {
    display_duration_ms: u32,
    queue: VecDeque<AchievementToast>,
    active: Option<(AchievementToast, u32)>,
    total_gamerscore_earned: u32,
}

impl Default for AchievementToastHost {
    fn default() -> Self {
        Self::new(4_500)
    }
}

impl AchievementToastHost {
    pub fn new(display_duration_ms: u32) -> Self {
        Self {
            display_duration_ms: display_duration_ms.clamp(1_000, 15_000),
            queue: VecDeque::new(),
            active: None,
            total_gamerscore_earned: 0,
        }
    }

    pub fn enqueue(&mut self, toast: AchievementToast) {
        let clean = toast.sanitized();
        if clean.is_unlocked() {
            self.total_gamerscore_earned =
                self.total_gamerscore_earned.saturating_add(clean.gamerscore_reward);
        }
        if self.active.is_none() {
            self.active = Some((clean, self.display_duration_ms));
        } else {
            self.queue.push_back(clean);
        }
    }

    pub fn tick(&mut self, dt_ms: u32) {
        if let Some((_, ref mut remaining)) = self.active {
            if *remaining <= dt_ms {
                self.active = self.queue.pop_front().map(|t| (t, self.display_duration_ms));
            } else {
                *remaining -= dt_ms;
            }
        }
    }

    pub fn active_toast(&self) -> Option<&AchievementToast> {
        self.active.as_ref().map(|(t, _)| t)
    }

    pub fn total_gamerscore_earned(&self) -> u32 {
        self.total_gamerscore_earned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_user_switching_and_achievement_toasts_work() {
        let mut svc = XboxUserService::new();
        svc.sign_in(XboxUserProfile {
            xuser_local_id: 1,
            xuid: 2533274790395904,
            gamertag: "FerroPilot".into(),
            modern_gamertag_suffix: "4201".into(),
            gamerscore: 12_450,
            is_guest: false,
            gamerpic_size_px: 256,
        });
        svc.sign_in(XboxUserProfile {
            xuser_local_id: 2,
            xuid: 2533274790395905,
            gamertag: "CoopWingman".into(),
            modern_gamertag_suffix: "1009".into(),
            gamerscore: 3_100,
            is_guest: false,
            gamerpic_size_px: 256,
        });
        assert_eq!(svc.active_user().unwrap().gamertag, "FerroPilot");
        assert!(svc.switch_active_user(2));
        assert_eq!(svc.active_user().unwrap().gamertag, "CoopWingman");
        assert!(svc.sign_out(2));
        assert_eq!(svc.active_user().unwrap().gamertag, "FerroPilot");

        let mut host = AchievementToastHost::new(3_000);
        host.enqueue(AchievementToast {
            achievement_id: "ach_4k120".into(),
            title: "Butter Smooth".into(),
            description: "Render 1000 frames under 0.5 ms UI budget.".into(),
            gamerscore_reward: 50,
            progress_percent: 120,
            is_rare: true,
        });
        assert_eq!(host.active_toast().unwrap().progress_percent, 100);
        assert_eq!(host.total_gamerscore_earned(), 50);
        host.tick(3_000);
        assert!(host.active_toast().is_none());
    }
}
