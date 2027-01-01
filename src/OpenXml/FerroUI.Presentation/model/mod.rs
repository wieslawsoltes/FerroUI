//! The document: what is in a presentation, and how it is read and written.

mod context;
mod lists;
mod placeholder;
mod presentation;
mod shape;
mod sheet;
mod template;
#[cfg(test)]
mod tests;

pub use context::SheetContext;
pub use lists::{CustomShow, Section};
pub use placeholder::{Placeholder, PlaceholderKind, PlaceholderSize};
pub use presentation::Presentation;
pub use shape::{Connection, Media, Shape, ShapeContent, ShapeLock};
pub use sheet::{Background, Sheet, SheetKind, TextStyles};
