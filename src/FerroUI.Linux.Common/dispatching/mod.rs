//! Shared GLib main-loop dispatcher base for Linux windowing backends.

pub mod glib_dispatcher_impl_base;

pub use glib_dispatcher_impl_base::{GlibDispatcherBackend, GlibDispatcherImplBase};
