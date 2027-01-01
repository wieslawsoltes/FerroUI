//! DrawingML: what the drawings of Office documents have in common (ECMA-376 Part 1, section 20
//! and 21.1). Presentations, text documents and spreadsheets use it for their shapes, pictures,
//! text boxes and charts.
//!
//! - [`color`], [`fill`], [`line`], [`effect`], [`picture`] and [`three_d`]: how a shape is
//!   painted; [`geometry`]: its outline; [`transform`]: where it is.
//! - [`designs`]: the colors and fonts of the galleries of themes.
//! - [`diagram`]: the shapes of SmartArt.
//! - [`looks`]: ready-made looks for the galleries of an editor.
//! - [`table`]: tables, their styles, their layout and their changes.
//! - [`text`]: the text in shapes, its inheritance, its layout and its changes.
//! - [`theme`]: the colors, fonts and styles of a document, and [`properties`]: what a shape says
//!   itself, and how both together give its [`Appearance`](properties::Appearance).
//!
//! Every type reads its element and writes it again. Lengths, angles and percentages stay the
//! integers of the markup (EMU, 60,000ths of a degree, thousandths of a percent), so a value that
//! nobody changes is written as it was.

#![forbid(unsafe_code)]

pub mod color;
pub mod designs;
pub mod diagram;
pub mod drawing;
pub mod effect;
pub mod fill;
pub mod geometry;
pub mod line;
pub mod looks;
pub mod picture;
pub mod properties;
pub mod snap;
pub mod table;
pub mod text;
pub mod theme;
pub mod three_d;
pub mod transform;
pub mod xml;
