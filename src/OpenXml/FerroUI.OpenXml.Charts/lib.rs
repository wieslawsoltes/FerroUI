//! The charts of Office documents (ECMA-376 Part 1, section 21.2): what is in their parts, and how
//! they look.
//!
//! [`ChartSpace::parse`] reads a chart part with the data that was saved in it, and [`draw`] draws
//! it as Office does: every kind of chart, with its axes, labels, legend, trendlines and styles.
//! The result knows where its parts are, so a program can select and animate them.
//!
//! [`edit::create`] makes a new chart from a table of cells, and [`edit::ChartEditor`] changes one:
//! its kind, its data, its elements and how they look. It changes the markup of the part, so what is
//! not understood here stays in the file. [`data::refresh`] takes new values from the cells, and a
//! [`ChartWorkbook`] is the workbook that a presentation or a text document has for a chart.
//!
//! [`pivot`] has the charts of pivot tables, which follow their table.
//!
//! [`ChartDrawing::next_part`], [`ChartDrawing::places`] and [`ChartSpace::properties_of`] are for
//! editors in which the parts are selected and formatted.
//!
//! [`figure`] draws shapes and pictures that are not on a slide, such as those in a chart.

#![forbid(unsafe_code)]

pub mod data;
mod draw;
pub mod edit;
mod extended;
pub mod figure;
mod kind;
mod looks;
pub mod model;
mod parts;
pub mod pivot;
mod read;
mod sample;
mod workbook;

pub use draw::{draw, AxisNumbers, ChartDrawing, DrawnPart, Part, Region};
pub use extended::with_all_series;
pub use kind::{ChartFamily, ChartKind, ScatterLines, Stacking};
pub use looks::{ChartColors, Place};
pub use model::ChartSpace;
pub use read::Defaults;
pub use sample::sample_workbook;
pub use workbook::{ChartTable, ChartWorkbook};
