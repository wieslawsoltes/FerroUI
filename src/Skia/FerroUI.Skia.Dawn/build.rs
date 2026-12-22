use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if env::var_os("DEP_FERROUI_BASE_XAML_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }

    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_shims)");
    if env::var("DEP_SKIA_GRAPHITE_SHIMS").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=ferro_skia_graphite_shims");
    }

    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_dawn)");
    println!("cargo:rustc-cfg=ferro_skia_graphite_dawn");

    if env::var("DEP_SKIA_GRAPHITE_DAWN").as_deref() != Ok("1") {
        println!(
            "cargo:warning=ferroui-skia-dawn requires FerroUI's patched skia-bindings built with \
             `FERROUI_SKIA_DAWN=1` (or `skia-bindings/dawn`) to link Dawn shims"
        );
    }
}
