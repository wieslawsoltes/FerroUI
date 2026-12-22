use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Four things depend on the target:
///
/// - Which GPU back end of Skia the build has. The Skia dependency is built
///   with Ganesh on OpenGL where the manifest of this crate asks for it; the
///   `ferro_skia_ganesh_gl` configuration tells the sources. Likewise Ganesh
///   on Vulkan and the `ferro_skia_vulkan` configuration.
/// - Skia's prebuilt archive for the browser uses Emscripten's script-based
///   setjmp and longjmp, which a module that unwinds with WebAssembly
///   exceptions (Rust 1.93 and later) does not provide:
///   `emscripten/emscripten_sjlj.cpp` provides them.
/// - Skia's Metal code uses `@available` checks, which compile to calls into
///   the compiler runtime (`__isPlatformVersionAtLeast`). Rust links without
///   the default libraries, so the clang runtime has to be named explicitly
///   on Apple targets.
/// - Which tables of ordinary drawing the crate carries for the kind of device of the target
///   (`tables_of_the_target`).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if env::var_os("DEP_FERROUI_BASE_XAML_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_ganesh_gl)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_vulkan)");
    // Given by the application with `RUSTFLAGS="--cfg ferro_skia_apple_ganesh"`: the manifest then
    // builds Skia with Ganesh on OpenGL and on Metal for Apple targets instead of Graphite.
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_apple_ganesh)");
    // The patched skia-bindings of the FerroUI repository says that the Skia it built carries the
    // Graphite Metal ownership fix (#622; `graphite_metal_ownership.rs`). Cargo gives the value to
    // the direct dependents of the binding, which this crate is on Apple targets with Graphite.
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_ownership_fixed)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_shims)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_ordinary_metal_libraries)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_ordinary_pipeline_record)");
    let has_graphite_shims = env::var("DEP_SKIA_GRAPHITE_SHIMS").as_deref() == Ok("1");
    if has_graphite_shims {
        println!("cargo:rustc-cfg=ferro_skia_graphite_shims");
    }
    if env::var("DEP_SKIA_GRAPHITE_METAL_OWNERSHIP").as_deref() == Ok("fixed") {
        println!("cargo:rustc-cfg=ferro_skia_graphite_ownership_fixed");
    } else if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple")
        && env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_err()
    {
        // Shown for a build of a path dependency; cargo keeps the warnings of the build scripts
        // of registry crates to itself, so the platform also logs it at run time.
        println!(
            "cargo:warning=skia-bindings without the FerroUI Graphite Metal ownership fix: Metal \
             pipelines leak (docs/apps.md, \"The Graphite Metal ownership fix\")"
        );
    }

    let has_opengl = env::var_os("CARGO_FEATURE_OPENGL").is_some();
    let has_metal = env::var_os("CARGO_FEATURE_METAL").is_some();
    let has_vulkan_interop = env::var_os("CARGO_FEATURE_VULKAN_INTEROP").is_some();

    // Keep in step with the target tables of the manifest.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten") {
        if has_opengl {
            println!("cargo:rustc-cfg=ferro_skia_ganesh_gl");
        }
        build_emscripten_sjlj();
    }
    if has_opengl && env::var("CARGO_CFG_WINDOWS").is_ok() {
        println!("cargo:rustc-cfg=ferro_skia_ganesh_gl");
    }
    if has_opengl && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-cfg=ferro_skia_ganesh_gl");
    }
    if has_opengl && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-cfg=ferro_skia_ganesh_gl");
    }
    // Apple targets in the configuration of the manifest that has Ganesh on OpenGL (macOS with CGL,
    // iOS with EAGL); the configuration is visible to the build script as `CARGO_CFG_*`.
    if has_opengl
        && env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple")
        && env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_ok()
    {
        println!("cargo:rustc-cfg=ferro_skia_ganesh_gl");
    }

    // Ganesh on Vulkan: on Linux (when `vulkan-interop` is enabled), elsewhere with `vulkan`.
    if has_vulkan_interop
        && (env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") || env::var("CARGO_FEATURE_VULKAN").is_ok())
    {
        println!("cargo:rustc-cfg=ferro_skia_vulkan");
    }

    // Graphite (`gpu/graphite`): on Metal for Apple targets without `ferro_skia_apple_ganesh`,
    // on Vulkan with `graphite-vulkan` (#1365), and on Dawn/WebGPU with `graphite-dawn` (#2416).
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_dawn)");
    let has_graphite_dawn = env::var("DEP_SKIA_GRAPHITE_DAWN").as_deref() == Ok("1")
        || env::var_os("CARGO_FEATURE_GRAPHITE_DAWN").is_some();
    if has_graphite_dawn {
        println!("cargo:rustc-cfg=ferro_skia_graphite_dawn");
    }
    if env::var_os("CARGO_FEATURE_GRAPHITE_DAWN").is_some()
        && env::var("DEP_SKIA_GRAPHITE_DAWN").as_deref() != Ok("1")
    {
        println!(
            "cargo:warning=ferroui-skia feature `graphite-dawn` requires FerroUI's patched \
             skia-bindings built with `FERROUI_SKIA_DAWN=1` (or `skia-bindings/dawn`) to link Dawn shims"
        );
    }
    let apple_graphite = has_metal
        && env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple")
        && env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_err();
    if apple_graphite || env::var("CARGO_FEATURE_GRAPHITE_VULKAN").is_ok() || has_graphite_dawn {
        println!("cargo:rustc-cfg=ferro_skia_graphite");
    }

    if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() != Ok("apple") {
        return;
    }

    tables_of_the_target();

    println!("cargo:rerun-if-changed=gpu/metal/frame_completion.m");
    let mut frame_build = cc::Build::new();
    if env::var_os("CARGO_FEATURE_NATIVE_FRAME_TESTS").is_some() {
        frame_build.define("FERROUI_NATIVE_FRAME_TESTS", None);
    }
    // The texture of a pipelined frame layer (Graphite only; the source is small and has no
    // dependency on Skia, so it is compiled for every Apple configuration).
    println!("cargo:rerun-if-changed=gpu/graphite/pipelined_layer_texture.m");
    frame_build.file("gpu/metal/frame_completion.m")
        .file("gpu/graphite/pipelined_layer_texture.m")
        .flag("-fobjc-arc").flag("-fblocks").flag("-fvisibility=hidden").compile("ferroui_frame_completion");
    // The thread pool of Graphite's pipeline compiles (Graphite only). When built against
    // FerroUI's patched `skia-bindings` (`DEP_SKIA_GRAPHITE_SHIMS=1`), the ABI-safe shims live
    // inside `skia-bindings/src/graphite.cpp` (compiled against Skia's own headers on every
    // platform). Fall back to compiling the standalone Apple C++ shims only when linking an
    // unpatched upstream `skia-bindings` archive.
    if env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_err() && !has_graphite_shims {
        println!("cargo:rerun-if-changed=gpu/graphite/pipeline_executor.cpp");
        println!("cargo:rerun-if-changed=gpu/graphite/pipeline_record.cpp");
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("gpu/graphite/pipeline_executor.cpp")
            .file("gpu/graphite/pipeline_record.cpp")
            .flag("-fvisibility=hidden")
            .flag("-fvisibility-inlines-hidden")
            .compile("ferroui_pipeline_executor");
    }
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=IOSurface");
    println!("cargo:rustc-link-lib=framework=Foundation");

    // The runtime of the iOS simulator is a library of its own: the one of
    // the devices has no slice for it, and the linker refuses the archive.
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

    // Without a directory clang did not find the library and echoed the name.
    if let Some(directory) = path.parent().filter(|directory| directory.is_dir() && path.is_file()) {
        println!("cargo:rustc-link-search=native={}", directory.display());
        // The runtime is a universal archive. The compiler takes the slice
        // of the target out of one when it puts a static library into the
        // library of this crate, for macOS only; for iOS the archive is
        // left to the linker of the final link, which reads universal
        // archives itself.
        if runtime == "clang_rt.osx" {
            println!("cargo:rustc-link-lib=static={runtime}");
        } else {
            println!("cargo:rustc-link-lib=static:-bundle={runtime}");
        }
    }
}

/// Whether the target is the iOS simulator.
fn simulator() -> bool {
    env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("sim")
        || env::var("TARGET").is_ok_and(|target| target == "x86_64-apple-ios")
}

/// The kind of device the tables of ordinary drawing of the crate are made for, by the name of
/// their files (`ordinary-<name>.<extension>`), when the target is one: macOS on Apple silicon,
/// iOS on a device and in its simulator, which loads only Metal libraries made for it. Keep the
/// names in step with `PLATFORMS` of `scripts/perf/metal-libraries.py`.
fn table_platform() -> Option<&'static str> {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("aarch64") {
        return None;
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => Some("macos-apple"),
        // Mac Catalyst draws with the GPU of the Mac and loads libraries of its own platform.
        Ok("ios") if env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("macabi") => None,
        Ok("ios") if simulator() => Some("ios-simulator"),
        Ok("ios") => Some("ios-apple"),
        _ => None,
    }
}

/// The tables of ordinary drawing the crate carries for the kind of device of the target
/// (docs/porting/gpu-rendering.md, "Pipelines made ahead of their first draw"): the Metal
/// libraries made when the crate was built (`gpu/metal/libraries/ordinary-<platform>.fmz`,
/// `metal_libraries.rs`) and the record of the pipelines of Graphite
/// (`gpu/graphite/records/ordinary-<platform>.fpr`, `gpu/graphite/pipeline_record.rs`). A table is
/// taken when its file is there: the configuration names that it is, and the variable where it
/// is, for `include_bytes!`. A table for another kind of device is a file and a name in
/// `table_platform`. Neither is taken with Ganesh, whose shader texts are others and which makes
/// no pipelines from a record.
fn tables_of_the_target() {
    println!("cargo:rerun-if-changed=gpu/metal/libraries");
    println!("cargo:rerun-if-changed=gpu/graphite/records");
    if env::var("CARGO_CFG_FERRO_SKIA_APPLE_GANESH").is_ok() {
        return;
    }
    let Some(platform) = table_platform() else {
        return;
    };
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo names the folder of the manifest"));
    let tables = [
        ("gpu/metal/libraries", "fmz", "ferro_skia_ordinary_metal_libraries", "FERROUI_SKIA_ORDINARY_METAL_LIBRARIES"),
        ("gpu/graphite/records", "fpr", "ferro_skia_ordinary_pipeline_record", "FERROUI_SKIA_ORDINARY_PIPELINE_RECORD"),
    ];
    for (folder, extension, configuration, variable) in tables {
        let file = manifest.join(folder).join(format!("ordinary-{platform}.{extension}"));
        if file.is_file() {
            println!("cargo:rustc-cfg={configuration}");
            println!("cargo:rustc-env={variable}={}", file.display());
        }
    }
}

/// Compiles the setjmp and longjmp support of Skia's archive (see the file) for
/// wasm32-unknown-emscripten. Rust 1.93 is the first release whose standard
/// library for the target unwinds with WebAssembly exceptions; with an earlier
/// one the module unwinds with script exceptions, and Emscripten's runtime
/// provides what this file defines.
fn build_emscripten_sjlj() {
    const SOURCE: &str = "emscripten/emscripten_sjlj.cpp";
    println!("cargo:rerun-if-changed={SOURCE}");

    // "rustc 1.99.0 (b940084d7 2026-09-28)"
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

    // The exception model of the module: the jump is a WebAssembly exception.
    cc::Build::new()
        .cpp(true)
        .file(SOURCE)
        .flag("-fwasm-exceptions")
        // EMCC_CFLAGS of the browser build carries a link setting for Skia.
        .flag("-Wno-unused-command-line-argument")
        .warnings(true)
        .compile("ferroui_emscripten_sjlj");
}
