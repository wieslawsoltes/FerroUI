use std::env;

/// Mirrors the target and feature dependency tables of `Cargo.toml` into `cfg(...)` flags so the
/// facade re-exports every compiled GPU driver crate without any native C/ObjC compilation of its
/// own (#2423).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    for cfg_name in [
        "ferro_skia_apple_ganesh",
        "ferro_skia_has_graphite",
        "ferro_skia_has_graphite_metal",
        "ferro_skia_has_graphite_vulkan",
        "ferro_skia_has_dawn",
        "ferro_skia_has_ganesh",
        "ferro_skia_has_ganesh_gl",
        "ferro_skia_has_ganesh_vulkan",
        "ferro_skia_has_ganesh_metal",
    ] {
        println!("cargo:rustc-check-cfg=cfg({cfg_name})");
    }

    let is_apple = env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple");
    let is_linux = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux");
    let is_windows = env::var("CARGO_CFG_WINDOWS").is_ok();
    let is_android = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android");
    let is_emscripten = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten");
    let apple_ganesh_cfg = env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_ok();

    let has_opengl = env::var_os("CARGO_FEATURE_OPENGL").is_some();
    let has_metal = env::var_os("CARGO_FEATURE_METAL").is_some();
    let has_vulkan_interop = env::var_os("CARGO_FEATURE_VULKAN_INTEROP").is_some();
    let has_vulkan = env::var_os("CARGO_FEATURE_VULKAN").is_some();
    let has_graphite_vulkan = env::var_os("CARGO_FEATURE_GRAPHITE_VULKAN").is_some();
    let has_graphite_dawn = env::var_os("CARGO_FEATURE_GRAPHITE_DAWN").is_some();
    let has_ganesh_feature = env::var_os("CARGO_FEATURE_GANESH").is_some();
    let has_ganesh_apple = env::var_os("CARGO_FEATURE_GANESH_APPLE").is_some();

    let apple_graphite_dep = is_apple && !apple_ganesh_cfg;
    let has_graphite = apple_graphite_dep || has_graphite_vulkan || has_graphite_dawn;
    let has_graphite_metal = apple_graphite_dep && has_metal;
    let has_graphite_vulkan_driver = has_graphite_vulkan;

    let default_ganesh_gl =
        is_linux || is_windows || is_android || is_emscripten || (is_apple && apple_ganesh_cfg);
    let has_ganesh_gl = has_opengl && (default_ganesh_gl || has_ganesh_feature || has_ganesh_apple);
    let has_ganesh_vulkan = has_vulkan_interop && (is_linux || has_vulkan);
    let has_ganesh_metal = is_apple && has_metal && (apple_ganesh_cfg || has_ganesh_apple);
    let has_ganesh = default_ganesh_gl || has_vulkan || has_ganesh_feature || has_ganesh_apple;

    if has_graphite {
        println!("cargo:rustc-cfg=ferro_skia_has_graphite");
    }
    if has_graphite_metal {
        println!("cargo:rustc-cfg=ferro_skia_has_graphite_metal");
    }
    if has_graphite_vulkan_driver {
        println!("cargo:rustc-cfg=ferro_skia_has_graphite_vulkan");
    }
    if has_graphite_dawn {
        println!("cargo:rustc-cfg=ferro_skia_has_dawn");
    }
    if has_ganesh {
        println!("cargo:rustc-cfg=ferro_skia_has_ganesh");
    }
    if has_ganesh_gl {
        println!("cargo:rustc-cfg=ferro_skia_has_ganesh_gl");
    }
    if has_ganesh_vulkan {
        println!("cargo:rustc-cfg=ferro_skia_has_ganesh_vulkan");
    }
    if has_ganesh_metal {
        println!("cargo:rustc-cfg=ferro_skia_has_ganesh_metal");
    }
}
