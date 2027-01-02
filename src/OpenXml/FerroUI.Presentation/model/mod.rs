//! The document: what is in a presentation, and how it is read and written.

mod comments;
mod compare;
mod context;
mod design;
pub(crate) mod diagram;
mod equation;
mod file_kind;
mod import;
mod legacy;
mod lists;
mod object;
mod outline;
mod paper;
mod placeholder;
mod presentation;
mod protection;
mod scale;
mod shape;
mod sheet;
mod template;
#[cfg(test)]
mod tests;
mod zoom;

pub(crate) use comments::new_guid;
pub use comments::{Comment, CommentAuthor, CommentStatus};
pub use compare::{Difference, DifferenceKind};
pub use context::SheetContext;
pub use design::Design;
pub use diagram::DiagramFrame;
pub use ferroui_drawingml::designs::{DesignColors, DesignFonts};
pub use file_kind::{FileKind, ThemeFile};
pub use import::PasteLook;
pub use lists::{CustomShow, Guide, Section};
pub(crate) use object::storage_part;
pub use object::{ObjectFile, ObjectInfo};
pub(crate) use outline::outline_of;
pub use outline::{Outline, OutlineSlide};
pub(crate) use paper::CORNERS;
pub use placeholder::{Placeholder, PlaceholderKind, PlaceholderSize};
pub(crate) use presentation::SlideLook;
pub use presentation::{Presentation, SheetRef};
pub use scale::SizeMode;
pub use shape::{Connection, Media, MediaBookmark, MediaCut, Shape, ShapeContent, ShapeLock};
pub use sheet::{Background, Sheet, SheetKind, TextStyles};
pub(crate) use template::{caption_layout, prompt, prompt_name, NEW_TITLE};
pub use zoom::{Zoom, ZoomTarget};
