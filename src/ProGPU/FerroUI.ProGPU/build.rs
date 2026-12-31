use std::env;
use std::path::PathBuf;

/// Whether the target is the iOS simulator.
fn simulator() -> bool {
    env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("sim")
        || env::var("TARGET").is_ok_and(|target| target == "x86_64-apple-ios")
}

/// The Apple GPU platform for bundled ordinary Metal shader library tables
/// (`metal_libraries/ordinary-<platform>.fmz`). Kept in step with `scripts/perf/metal-libraries.py`.
fn table_platform() -> Option<&'static str> {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("aarch64") {
        return None;
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => Some("macos-apple"),
        Ok("ios") if env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("macabi") => None,
        Ok("ios") if simulator() => Some("ios-simulator"),
        Ok("ios") => Some("ios-apple"),
        _ => None,
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=metal_libraries");
    println!("cargo:rerun-if-changed=../FerroUI.ProGPU.Rust/dxbc_libraries");
    println!("cargo:rustc-check-cfg=cfg(ferro_progpu_ordinary_metal_libraries)");
    println!("cargo:rustc-check-cfg=cfg(ferro_progpu_ordinary_dxbc_libraries)");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let dxbc = manifest
            .join("..")
            .join("FerroUI.ProGPU.Rust")
            .join("dxbc_libraries")
            .join("ordinary-dx12-sm51.fdz");
        if dxbc.is_file() {
            println!("cargo:rustc-cfg=ferro_progpu_ordinary_dxbc_libraries");
            println!(
                "cargo:rustc-env=FERROUI_PROGPU_ORDINARY_DXBC_LIBRARIES={}",
                dxbc.display()
            );
        }
        return;
    }

    if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() != Ok("apple") {
        return;
    }
    let Some(platform) = table_platform() else {
        return;
    };
    let file = manifest
        .join("metal_libraries")
        .join(format!("ordinary-{platform}.fmz"));
    if file.is_file() {
        println!("cargo:rustc-cfg=ferro_progpu_ordinary_metal_libraries");
        println!("cargo:rustc-env=FERROUI_PROGPU_ORDINARY_METAL_LIBRARIES={}", file.display());
    }
}
