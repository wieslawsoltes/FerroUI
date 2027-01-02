#[cfg(feature = "ferroui")]
fn main() {
    // Export the XAML type model of this crate so downstream applications compiling XAML
    // against `SpatialCanvas` and `SpatialMinimap` discover them via `links`.
    ferroui_build_scan::export::Export::from_env().run();
}

#[cfg(not(feature = "ferroui"))]
fn main() {}
