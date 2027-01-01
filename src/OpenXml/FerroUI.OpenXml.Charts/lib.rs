//! The charts of Office documents (ECMA-376 Part 1, section 21.2): what is in their parts, and how
//! they look.
//!
//! [`ChartSpace::parse`] reads a chart part with the data that was saved in it, and [`draw`] draws
//! it as Office does: every kind of chart, with its axes, labels, legend, trendlines and styles.
//! The result knows where its parts are, so a program can select and animate them.

#![forbid(unsafe_code)]

mod draw;
pub mod model;
mod read;

pub use draw::{draw, ChartDrawing, DrawnPart, Part, Region};
pub use model::ChartSpace;
pub use read::Defaults;
