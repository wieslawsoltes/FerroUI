//! Optional Xbox Live (`XUser`, Achievements) & PlayFab Foundation Mode MVVM Adapters
//! (Issue #1731, Epic E8.2).
//!
//! Strictly optional crate with zero core FerroUI binary-size overhead when unused:
//! - [`XboxUserService`] / [`XboxUserProfile`]: active `XUserHandle` gamertag, gamerpic buffer
//!   descriptor, multi-user switching, and `XGameUiShowPlayerPickerAsync` bridge.
//! - [`AchievementToastHost`] / [`AchievementToast`]: achievement & gamerscore toast queue.
//! - [`PlayFabFoundationAdapter`]: reactive ViewModels for Player Profile, Virtual Economy /
//!   Storefront, Matchmaking Lobbies, Party Voice status, Leaderboards, and 10K-player zero-cert
//!   Private Playtest telemetry/feedback.

pub mod playfab;
pub mod xbox_live;

pub use playfab::{
    LeaderboardEntry, MatchmakingLobby, PartyVoiceMember, PlayFabFoundationAdapter,
    PlayFabPlayerProfile, PrivatePlaytestFeedback, StorefrontItem, VirtualCurrencyBalance,
};
pub use xbox_live::{AchievementToast, AchievementToastHost, XboxUserProfile, XboxUserService};
