use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if env::var_os("DEP_FERROUI_RENDERING_CONTRACTS_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }

    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_ownership_fixed)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_graphite_shims)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_ordinary_metal_libraries)");
    println!("cargo:rustc-check-cfg=cfg(ferro_skia_ordinary_pipeline_record)");

    let has_graphite_shims = env::var("DEP_SKIA_GRAPHITE_SHIMS").as_deref() == Ok("1");
    if has_graphite_shims {
        println!("cargo:rustc-cfg=ferro_skia_graphite_shims");
    }

    let is_apple = env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple");
    let has_metal = env::var_os("CARGO_FEATURE_METAL").is_some();

    if env::var("DEP_SKIA_GRAPHITE_METAL_OWNERSHIP").as_deref() == Ok("fixed") {
        println!("cargo:rustc-cfg=ferro_skia_graphite_ownership_fixed");
    } else if is_apple && has_metal {
        println!(
            "cargo:warning=skia-bindings without the FerroUI Graphite Metal ownership fix: Metal \
             pipelines leak (docs/apps.md, \"The Graphite Metal ownership fix\")"
        );
    }

    // The binding of another language draws images that are no textures: the provider of the recorder
    // (`graphite/image_provider.rs`), for which every Graphite of every platform has the same class.
    if env::var_os("CARGO_FEATURE_LANGUAGE_BINDING").is_some() {
        println!("cargo:rerun-if-changed=graphite/image_provider.cpp");
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("graphite/image_provider.cpp")
            .flag_if_supported("-fvisibility=hidden")
            .flag_if_supported("-fvisibility-inlines-hidden")
            .compile("ferroui_image_provider");
    }

    // The thread pool of the pipelines, where there is one: each job holds the gate of `pipeline_gate.rs`.
    if is_apple || has_graphite_shims {
        println!("cargo:rerun-if-changed=graphite/pipeline_executor.cpp");
        let mut executor = cc::Build::new();
        executor
            .cpp(true)
            .std("c++17")
            .file("graphite/pipeline_executor.cpp")
            .flag_if_supported("-fvisibility=hidden")
            .flag_if_supported("-fvisibility-inlines-hidden")
            // Skia is built without the types of its classes, which a class made from one of them would name.
            .flag_if_supported("-fno-rtti")
            .flag_if_supported("/GR-");
        if !has_graphite_shims {
            executor.define("FERROUI_MAKES_THE_POOL", None);
        }
        executor.compile("ferroui_pipeline_executor");
    }

    if !is_apple {
        return;
    }

    if has_metal {
        tables_of_the_target();

        println!("cargo:rerun-if-changed=metal/frame_completion.m");
        println!("cargo:rerun-if-changed=graphite/pipelined_layer_texture.m");
        let mut frame_build = cc::Build::new();
        if env::var_os("CARGO_FEATURE_NATIVE_FRAME_TESTS").is_some() {
            frame_build.define("FERROUI_NATIVE_FRAME_TESTS", None);
        }
        frame_build
            .file("metal/frame_completion.m")
            .file("graphite/pipelined_layer_texture.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .flag("-fvisibility=hidden")
            .compile("ferroui_frame_completion");

        println!("cargo:rustc-link-lib=framework=Metal");
        println!("cargo:rustc-link-lib=framework=IOSurface");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }

    // Fallback Apple C++ shims when linking an unpatched upstream `skia-bindings` archive.
    if !has_graphite_shims {
        println!("cargo:rerun-if-changed=graphite/pipeline_record.cpp");
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("graphite/pipeline_record.cpp")
            .flag("-fvisibility=hidden")
            .flag("-fvisibility-inlines-hidden")
            .compile("ferroui_pipeline_record");
    }

    link_apple_clang_rt();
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

fn simulator() -> bool {
    env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("sim")
        || env::var("TARGET").is_ok_and(|target| target == "x86_64-apple-ios")
}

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

fn tables_of_the_target() {
    println!("cargo:rerun-if-changed=metal/libraries");
    println!("cargo:rerun-if-changed=graphite/records");
    let Some(platform) = table_platform() else {
        return;
    };
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo names the folder of the manifest"));
    let tables = [
        ("metal/libraries", "fmz", "ferro_skia_ordinary_metal_libraries", "FERROUI_SKIA_ORDINARY_METAL_LIBRARIES"),
        ("graphite/records", "fpr", "ferro_skia_ordinary_pipeline_record", "FERROUI_SKIA_ORDINARY_PIPELINE_RECORD"),
    ];
    for (folder, extension, configuration, variable) in tables {
        let file = manifest.join(folder).join(format!("ordinary-{platform}.{extension}"));
        if file.is_file() {
            println!("cargo:rustc-cfg={configuration}");
            println!("cargo:rustc-env={variable}={}", file.display());
        }
    }
}
