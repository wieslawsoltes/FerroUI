#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("control-catalog-xbox is a UWP application. Build and package it for x86_64-pc-windows-msvc.");
}

#[cfg(windows)]
fn main() {
    ferroui_uwp::run_app_with_surface(host::surface_kind(), host::create_app_builder);
}

#[cfg(windows)]
mod host;

#[cfg(all(windows, feature = "debug-server"))]
mod debug_state;
