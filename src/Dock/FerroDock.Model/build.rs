//! Exports the type model of the crate (the markup extensions) for the crates that compile markup
//! against it.
fn main() {
    ferroui_build_scan::export::Export::from_env().run();
}
