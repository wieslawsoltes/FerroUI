//! A complete editor of Word documents in one window.
//!
//! All that edits and draws is in [`ferroui_controls_word`]. The ribbon, the page for files and the
//! window come from [`studio_support`], which gets the commands of the editor as a table and asks
//! [`Word`] what it can do now.

mod backstage;
mod host;
mod studio;
mod tabs;
pub mod templates;
#[cfg(test)]
mod tests;
pub mod theme;

pub use host::{Switch, Word};
pub use studio::Studio;
