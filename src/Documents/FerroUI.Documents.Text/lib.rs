//! The layout of one paragraph of a document, on the rendering contracts of FerroUI and nothing
//! above them.
//!
//! 1. [`TextContext`] resolves a [`RunStyle`] to fonts ([`TextStyle`]) and keeps them.
//! 2. [`TextContext::shape`] turns the text of a paragraph with its runs into a
//!    [`ShapedParagraph`]: glyphs, widths and places to break. It does not depend on the width of
//!    the lines, so a change of the width only breaks the lines again.
//! 3. [`ShapedParagraph::break_line`] makes one [`Line`] in the width the caller has for it; the
//!    next line can have another one (columns, floating objects, a first line indent).
//! 4. A line gives its [visual runs](ShapedParagraph::visual_runs) to draw, positions of
//!    characters, hits and selection spans.
//!
//! Lengths are device-independent pixels, text is UTF-16, and offsets count its units. These
//! characters have a meaning of their own: tab (U+0009), line break (U+000A, U+000B, U+2028), page
//! break (U+000C), column break (U+000E), and the object replacement character (U+FFFC) of a run
//! with an object.

mod break_line;
mod correct;
mod fonts;
mod shape;
mod style;
mod symbols;
mod view;

pub use break_line::{
    Alignment, Hyphenator, Line, LineEnd, LineOptions, PlacedTab, TabAlign, TabStop,
};
pub use correct::{correct, curved_quote, CorrectOptions, Correction};
pub use fonts::{Face, TextContext};
pub use shape::{
    BreakKind, InlineObject, Item, ItemKind, Kinsoku, ParagraphSource, Run, RunContent,
    ShapedParagraph, TabTo,
};
pub use style::{Caps, FontSlot, FontSpec, RunStyle, TextStyle};
pub use symbols::symbol_to_unicode;
pub use view::{Hit, VisualRun};

#[cfg(test)]
mod tests;
