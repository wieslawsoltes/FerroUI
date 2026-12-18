//! The services of the ReactiveUI docking models: the dispatcher contract of the models, and the
//! ReactiveUI services of the original `Dock.Model.ReactiveUI.Services` (window lifecycle,
//! navigation, busy, confirmation and dialog overlays, dispatchers).
//!
//! Services follow FerroUI's reactive thread affinity and use the shared System,
//! Rx, and ReactiveUI ports. They have no dependency on controls or windowing.
mod i_dock_dispatcher;
pub use i_dock_dispatcher::IDockDispatcher;

/// Window lifecycle cleanup services.
pub mod lifecycle;
/// ReactiveUI routing models and docking navigation.
pub mod navigation;
/// Busy, confirmation, and dialog overlays.
pub mod overlays;
#[cfg(test)]
mod test_environment;
/// Default dispatcher implementations.
pub mod threading;
