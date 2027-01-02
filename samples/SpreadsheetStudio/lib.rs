//! A complete editor of Excel workbooks in one window.
//!
//! All that edits, calculates and draws is in [`ferroui_controls_spreadsheet`] and the crates below
//! it. The ribbon, the page for files and the window come from [`studio_support`], which gets the
//! commands of the editor as a table and asks [`Excel`] what it can do now.

mod backstage;
mod host;
mod studio;
mod tabs;
pub mod templates;
#[cfg(test)]
mod tests;
pub mod theme;

pub use host::{Excel, Switch};
pub use studio::Studio;
