//! Flux Relay: a deterministic physics puzzle campaign presented by live UI controls.
//!
//! The game model has no UI dependency. Run its campaign regressions with
//! `cargo test -p flux-relay --no-default-features --lib`. The `ui` feature adds
//! the control tree; `skia` and `preview` select desktop and headless hosts.

pub mod levels;
pub mod model;

#[cfg(feature = "ui")]
mod theme;
#[cfg(feature = "ui")]
pub mod ui;

#[cfg(feature = "ui")]
pub use theme::{font_options, install_theme_fonts};
#[cfg(feature = "ui")]
pub use ui::flux_relay;
