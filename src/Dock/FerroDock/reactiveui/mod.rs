//! FerroUI metadata for the original ReactiveUI docking model library.
/// Identity-preserving views of the original model classes.
pub mod reactive_metadata;
mod register_types;
pub(crate) use register_types::register_types;
/// The reactive user control of the ReactiveUI services, for views of their models.
pub mod services;

#[cfg(test)]
mod construction_tests;
