//! Page layout for the documents of [`ferroui_word_model`], on the rendering contracts of
//! FerroUI.

#![forbid(unsafe_code)]

mod context;
mod diagrams;
mod exclusion;
mod figure;
mod flow;
mod headings;
mod hyphens;
mod lines;
mod locate;
mod math;
mod node;
mod objects;
mod page;
mod paint;
mod reading;
mod shape;
mod table;
#[cfg(test)]
mod tests;
mod texts;
mod turn;
mod units;
mod vml;

pub use context::{Arrangement, Markup, Options, Outlining};
pub use diagrams::{DocumentDiagram, EmptyPlace};
pub use ferroui_drawingml::drawing::{DrawTarget, Scene};
pub use ferroui_openxml_math as equations;
pub use headings::HeadingPlace;
pub use locate::{
    Caret, CellPlace, EquationHit, EquationPart, EquationPlace, InkTouch, Locator, ObjectPlace,
    Patch, Reach, TableEdge, TextHit,
};
pub use page::{Layout, PageEdge};
pub use paint::{
    bitmap_png, document_theme, draw_stroke, read_diagram, scene_bitmap, write_diagram,
    DocumentChart, PagePainter, PaintOptions, Pale, BORDER_PICTURES,
};
pub use reading::{StoryReading, TextLook};
pub use shape::author_color;
pub use texts::ParagraphPlace;
