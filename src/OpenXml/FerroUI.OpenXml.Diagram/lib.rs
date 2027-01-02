//! The diagrams (SmartArt) of Office documents (ECMA-376 Part 1, section 21.4).
//!
//! A diagram is saved as four parts: its data ([`model::DataModel`]), which is an outline of nodes
//! with texts, the definition of its layout ([`model::LayoutDefinition`]), which is a small program
//! that makes shapes from the data, and a style and the colors for the shapes. [`Diagram::layout`]
//! runs that program and gives the shapes back, as the ones that Office saves next to the parts.
//!
//! [`Diagram::create`] makes a new diagram with a layout, a style and the colors of the [`gallery`],
//! and the functions of [`Diagram`] change its nodes and its looks.

#![forbid(unsafe_code)]

pub mod drawing;
mod edit;
pub mod gallery;
mod layout;
pub mod model;
mod package;

pub use edit::{NodePlace, OutlineEntry, ShapeChange};
pub use gallery::{ColorsKind, LayoutCategory, LayoutKind, StyleKind};
pub use layout::{DiagramLayout, ShapeSource};

use model::{ColorsDefinition, DataModel, LayoutDefinition, StyleDefinition};

/// The four parts of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagram {
    pub data: DataModel,
    pub layout: LayoutDefinition,
    pub style: StyleDefinition,
    pub colors: ColorsDefinition,
}
