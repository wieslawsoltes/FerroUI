//! FerroUI OpenGL controls and compositor interop.
//!
//! Houses [`controls::OpenGlControlBase`], [`composition::OpenGlCompositionInterop`],
//! and XAML type registration ([`register_types`], [`ASSEMBLY`]), while re-exporting
//! the standalone OpenGL platform contracts from [`ferroui_opengl`].

pub use ferroui_opengl::*;

pub mod composition;
pub mod controls;

mod register_types;
mod rust_paths;

pub use register_types::{register_types, ASSEMBLY};

#[cfg(test)]
mod default_xml_namespace_tests;
