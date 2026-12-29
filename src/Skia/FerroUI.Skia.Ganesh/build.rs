use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if env::var_os("DEP_FERROUI_RENDERING_CONTRACTS_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }

    let is_apple = env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple");
    let has_metal = env::var_os("CARGO_FEATURE_METAL").is_some();
    if is_apple && has_metal {
        println!("cargo:rerun-if-changed=metal/frame_completion.m");
        cc::Build::new()
            .file("metal/frame_completion.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .flag("-fvisibility=hidden")
            .compile("ferroui_ganesh_frame_completion");
        println!("cargo:rustc-link-lib=framework=Metal");
        println!("cargo:rustc-link-lib=framework=IOSurface");
        println!("cargo:rustc-link-lib=framework=Foundation");
        link_apple_clang_rt();
    }
}

fn simulator() -> bool {
    env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("sim")
        || env::var("TARGET").is_ok_and(|target| target == "x86_64-apple-ios")
}

fn link_apple_clang_rt() {
    let runtime = match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => "clang_rt.osx",
        Ok("ios") if simulator() => "clang_rt.iossim",
        Ok("ios") => "clang_rt.ios",
        _ => return,
    };

    let output = Command::new("clang").arg(format!("--print-file-name=lib{runtime}.a")).output();
    let Ok(output) = output else {
        return;
    };

    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let path = Path::new(&path);

    if let Some(directory) = path.parent().filter(|directory| directory.is_dir() && path.is_file()) {
        println!("cargo:rustc-link-search=native={}", directory.display());
        if runtime == "clang_rt.osx" {
            println!("cargo:rustc-link-lib=static={runtime}");
        } else {
            println!("cargo:rustc-link-lib=static:-bundle={runtime}");
        }
    }
}
