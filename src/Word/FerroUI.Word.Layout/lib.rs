//! Page layout for the documents of [`ferroui_word_model`], on the rendering contracts of
//! FerroUI.

#![forbid(unsafe_code)]

mod context;
mod exclusion;
mod flow;
mod lines;
mod node;
mod objects;
mod page;
mod shape;
mod table;
mod units;

pub use context::{Markup, Options};
pub use page::Layout;
