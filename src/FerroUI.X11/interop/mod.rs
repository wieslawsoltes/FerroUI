//! The libraries of GLib and GTK, opened at run time.

pub use ferroui_linux_common::interop::glib;
pub mod gtk_interop_helper;

pub use gtk_interop_helper::GtkInteropHelper;
