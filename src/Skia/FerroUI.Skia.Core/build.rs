use std::env;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if env::var_os("DEP_FERROUI_RENDERING_CONTRACTS_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten") {
        build_emscripten_sjlj();
    }
}

/// Compiles the setjmp and longjmp support of Skia's archive for `wasm32-unknown-emscripten`.
/// Rust 1.93 is the first release whose standard library for the target unwinds with WebAssembly
/// exceptions; with an earlier one the module unwinds with script exceptions, and Emscripten's
/// runtime provides what this file defines.
fn build_emscripten_sjlj() {
    const SOURCE: &str = "emscripten/emscripten_sjlj.cpp";
    println!("cargo:rerun-if-changed={SOURCE}");

    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = Command::new(rustc).arg("--version").output().ok();
    let minor = version
        .as_ref()
        .and_then(|output| String::from_utf8_lossy(&output.stdout).split_whitespace().nth(1).map(str::to_string))
        .and_then(|release| release.split('.').nth(1).and_then(|minor| minor.parse::<u32>().ok()));
    if let Some(minor) = minor.filter(|minor| *minor < 93) {
        panic!(
            "the browser build needs Rust 1.93 or later, which unwinds with WebAssembly exceptions on wasm32-unknown-emscripten (this is 1.{minor}); see scripts/browser/setup.sh"
        );
    }

    cc::Build::new()
        .cpp(true)
        .file(SOURCE)
        .flag("-fwasm-exceptions")
        .flag("-Wno-unused-command-line-argument")
        .warnings(true)
        .compile("ferroui_emscripten_sjlj");
}
