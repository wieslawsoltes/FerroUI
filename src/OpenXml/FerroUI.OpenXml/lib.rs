//! The core of Office Open XML files (`.docx`, `.xlsx`, `.pptx`): what WordprocessingML,
//! SpreadsheetML and PresentationML have in common (ECMA-376, ISO/IEC 29500).
//!
//! - [`Package`]: the ZIP container with its parts, content types and relationships. Parts that
//!   are not touched are written back byte for byte.
//! - [`xml`]: a namespace-aware pull reader that borrows from the text, an element tree and a
//!   streaming writer.
//! - [`compatibility`]: markup compatibility (`mc:AlternateContent`).
//! - [`ink`]: strokes of a pen (InkML).
//! - [`properties`]: the core, extended and custom properties.
//! - [`units`]: the measures and simple types of the markup.
//! - [`schema`]: the order of child elements and the types of attributes, and validation.
//!
//! The crate has no dependency on the UI crates.

#![forbid(unsafe_code)]

pub mod compatibility;
pub mod ct;
mod error;
pub mod flat;
pub mod ink;
mod ns;
mod package;
pub mod password;
pub mod properties;
pub mod rel;
#[cfg(feature = "schema")]
pub mod schema;
mod small_str;
pub mod units;
pub mod xml;
pub mod zip;

pub use error::{Error, Result};
pub use ns::Ns;
pub use package::{
    relative_target, resolve_target, OpenOptions, Package, Part, Relationship, Relationships,
};
pub use small_str::SmallStr;
pub use xml::Element;
