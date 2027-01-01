//! The equations of Office files (ECMA-376 Part 1, chapter 22): read, laid out, drawn, edited and
//! written.
//!
//! [`Math::read`] takes `m:oMath` or `m:oMathPara`, and [`Math::to_element`] gives it back with
//! everything in it that this crate does not know. [`MathContext::lay_out`] makes a [`MathLayout`]
//! of it, with the tables that a font for mathematics has for that (the OpenType `MATH` table),
//! and with usual values when a font has none.
//!
//! # In a line of text
//!
//! An equation in the text is an object with a width, an ascent and a descent. It is drawn with
//! its origin on the baseline of the line:
//!
//! ```no_run
//! # use ferroui_drawingml::{color::Rgba, drawing::DrawTarget};
//! # use ferroui_geometry::Point;
//! # use ferroui_openxml::Element;
//! # use ferroui_openxml_math::{LayoutOptions, Math, MathContext, RunFormat};
//! # fn example(context: &MathContext, element: &Element, target: &mut dyn DrawTarget, origin: Point) {
//! let math = Math::read(element);
//! let options = LayoutOptions::new(RunFormat::new(16.0, Rgba::BLACK, "Calibri"));
//! let layout = context.lay_out(&math, &options);
//! // The line gets an object of this size:
//! let size = (layout.width, layout.ascent, layout.descent);
//! layout.draw(target, origin);
//! # let _ = size;
//! # }
//! ```
//!
//! [`MathContext::lay_out_pieces`] gives the same equation in pieces, for a line that may be
//! broken between them.
//!
//! # On lines of its own
//!
//! For `m:oMathPara` the options need the width of the text as [`LayoutOptions::width`]. The
//! equations are broken at their operators and aligned in it, and the layout is as wide as that.
//! The settings of the document (`m:mathPr`) go into [`LayoutOptions::defaults`].
//!
//! # Styles and themes
//!
//! A run has the properties of its document, `w:rPr` or `a:rPr`. What they mean depends on styles
//! and themes that only the program around this crate knows, so it can give its own [`Formats`].
//!
//! # Editing
//!
//! A [`Position`] is a place in the model: the way through objects and their arguments, and an
//! offset. The layout says where it is on the screen ([`MathLayout::caret`]), and what is at a
//! point ([`MathLayout::hit`]). [`Math::type_character`] types as Word does, which builds up its
//! linear format: `a/b` and a space make a fraction. [`Math::insert_template`] puts an object
//! around a selection. There is no undo, as a program keeps a copy of the [`Math`] for that.
//!
//! [`Math::from_linear`] and [`Math::from_latex`] read whole equations from text, and
//! [`Math::to_linear`] and [`Math::to_latex`] write them.

#![forbid(unsafe_code)]

mod alphabet;
mod edit;
mod font;
mod latex;
mod layout;
mod linear;
mod model;
mod operators;
mod position;
mod symbols;

pub use edit::Template;
pub use font::MathContext;
pub use layout::*;
pub use model::*;
pub use position::{Position, Range, Selection, Step};
