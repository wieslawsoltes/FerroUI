//! PowerPoint presentations (`.pptx` and its like): PresentationML (ECMA-376 Part 1, section 19).
//! Files of PowerPoint 97 to 2003 (`.ppt`) are read too, and become presentations of this kind.
//!
//! - [`model`]: the presentation with its slides, layouts, masters and notes, read from a file and
//!   written to one. A document is cheap to clone: everything in it is shared, and a change
//!   copies only what it touches.
//! - [`render`]: slides laid out and drawn through the rendering contracts.
//!
//! What slides have in common with other Office documents is in `ferroui-drawingml`: shapes, fills,
//! text and tables.

#![forbid(unsafe_code)]

mod binary;
pub mod edit;
pub mod model;
pub mod render;
pub mod reveal;
pub mod show;
pub mod timing;
pub mod transition;
