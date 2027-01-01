//! DrawingML, the drawing language of Office documents (ECMA-376 Part 1, chapters 20 and 21).
//!
//! The crate holds what Word, Excel and PowerPoint documents have in common: theme colors and their
//! transforms, and the geometry of preset and custom shapes. It draws through
//! [`ferroui_rendering_contracts`] alone, so a document renders without a window and without the
//! controls of FerroUI.

pub mod color;
pub mod geometry;
