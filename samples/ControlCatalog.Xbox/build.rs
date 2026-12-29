//! Link ControlCatalog.Xbox as a UWP / AppContainer application with desktop
//! libraries delay-loaded so the executable loads cleanly on Xbox Series X|S.

mod uwp_link;

fn main() {
    println!("cargo:rerun-if-changed=uwp_link.rs");
    uwp_link::configure();
}
