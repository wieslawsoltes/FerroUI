//! PlayFab Foundation Mode reactive MVVM adapter (Profile, Economy/Storefront, Matchmaking,
//! Party Voice, Leaderboards, and 10K-player Private Playtest telemetry/feedback, Epic E8.2).

use serde::{Deserialize, Serialize};

/// PlayFab Foundation Mode player profile snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayFabPlayerProfile {
    pub playfab_id: String,
    pub display_name: String,
    pub title_id: String,
    pub playtest_cohort: Option<String>,
}

/// Virtual currency balance for in-game storefronts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualCurrencyBalance {
    pub code: String,
    pub amount: u64,
}

/// Storefront catalog entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorefrontItem {
    pub item_id: String,
    pub display_name: String,
    pub currency_code: String,
    pub price: u64,
    pub owned: bool,
}

/// Party voice & text member state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyVoiceMember {
    pub entity_id: String,
    pub gamertag: String,
    pub is_talking: bool,
    pub is_muted: bool,
    pub stt_captions_enabled: bool,
}

/// Matchmaking lobby state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakingLobby {
    pub lobby_id: String,
    pub region: String,
    pub max_players: u32,
    pub members: Vec<PartyVoiceMember>,
    pub crossplay_enabled: bool,
}

/// Ranked leaderboard entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub rank: u32,
    pub display_name: String,
    pub score: i64,
}

/// 10K-player zero-certification Private Playtest feedback & ProGPU telemetry report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrivatePlaytestFeedback {
    pub playtest_code: String,
    pub category: String,
    pub message: String,
    pub avg_ui_gpu_us: u32,
    pub vram_bytes: u64,
}

/// Reactive MVVM facade for Microsoft's free **PlayFab Foundation Mode** services.
#[derive(Clone, Debug, Default)]
pub struct PlayFabFoundationAdapter {
    pub profile: Option<PlayFabPlayerProfile>,
    pub wallets: Vec<VirtualCurrencyBalance>,
    pub storefront: Vec<StorefrontItem>,
    pub lobby: Option<MatchmakingLobby>,
    pub leaderboard: Vec<LeaderboardEntry>,
    pub submitted_playtest_reports: Vec<PrivatePlaytestFeedback>,
}

impl PlayFabFoundationAdapter {
    pub fn new(title_id: impl Into<String>, playfab_id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            profile: Some(PlayFabPlayerProfile {
                playfab_id: playfab_id.into(),
                display_name: display_name.into(),
                title_id: title_id.into(),
                playtest_cohort: None,
            }),
            ..Default::default()
        }
    }

    pub fn set_currency(&mut self, code: impl Into<String>, amount: u64) {
        let code = code.into();
        if let Some(w) = self.wallets.iter_mut().find(|w| w.code == code) {
            w.amount = amount;
        } else {
            self.wallets.push(VirtualCurrencyBalance { code, amount });
        }
    }

    pub fn currency_balance(&self, code: &str) -> u64 {
        self.wallets.iter().find(|w| w.code == code).map_or(0, |w| w.amount)
    }

    /// Executes an atomic local-optimistic storefront purchase against PlayFab wallet balances.
    pub fn purchase_item(&mut self, item_id: &str) -> bool {
        let Some(idx) = self.storefront.iter().position(|i| i.item_id == item_id && !i.owned) else {
            return false;
        };
        let (code, price) = (
            self.storefront[idx].currency_code.clone(),
            self.storefront[idx].price,
        );
        let Some(wallet) = self.wallets.iter_mut().find(|w| w.code == code) else {
            return false;
        };
        if wallet.amount < price {
            return false;
        }
        wallet.amount -= price;
        self.storefront[idx].owned = true;
        true
    }

    /// Updates the leaderboard sorted in descending score order with 1-based rank assignment.
    pub fn upsert_leaderboard_score(&mut self, display_name: impl Into<String>, score: i64) {
        let name = display_name.into();
        if let Some(entry) = self.leaderboard.iter_mut().find(|e| e.display_name == name) {
            entry.score = entry.score.max(score);
        } else {
            self.leaderboard.push(LeaderboardEntry {
                rank: 0,
                display_name: name,
                score,
            });
        }
        self.leaderboard.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.display_name.cmp(&b.display_name)));
        for (i, entry) in self.leaderboard.iter_mut().enumerate() {
            entry.rank = (i + 1) as u32;
        }
    }

    /// Submits a 10K-player Private Playtest feedback + ProGPU telemetry packet.
    pub fn submit_playtest_feedback(&mut self, report: PrivatePlaytestFeedback) -> bool {
        if report.playtest_code.trim().is_empty() || report.message.trim().is_empty() {
            return false;
        }
        self.submitted_playtest_reports.push(report);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playfab_foundation_store_leaderboard_and_playtest_feedback_work() {
        let mut pf = PlayFabFoundationAdapter::new("TITLE1731", "PF9901", "FerroPilot");
        pf.set_currency("CR", 1000);
        pf.storefront.push(StorefrontItem {
            item_id: "visor_skin_hdr".into(),
            display_name: "HDR Emissive Visor".into(),
            currency_code: "CR".into(),
            price: 600,
            owned: false,
        });

        assert!(pf.purchase_item("visor_skin_hdr"));
        assert_eq!(pf.currency_balance("CR"), 400);
        assert!(!pf.purchase_item("visor_skin_hdr")); // already owned

        pf.upsert_leaderboard_score("Alpha", 4200);
        pf.upsert_leaderboard_score("Beta", 9500);
        assert_eq!(pf.leaderboard[0].display_name, "Beta");
        assert_eq!(pf.leaderboard[0].rank, 1);
        assert_eq!(pf.leaderboard[1].rank, 2);

        assert!(pf.submit_playtest_feedback(PrivatePlaytestFeedback {
            playtest_code: "XBOX-PT-10K-001".into(),
            category: "Perf".into(),
            message: "4K120 HUD stays steady at 310 us".into(),
            avg_ui_gpu_us: 310,
            vram_bytes: 18 * 1024 * 1024,
        }));
        assert_eq!(pf.submitted_playtest_reports.len(), 1);
    }
}
