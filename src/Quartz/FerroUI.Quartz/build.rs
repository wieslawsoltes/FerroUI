fn main() {
    println!("cargo:rerun-if-changed=native.m");
    println!("cargo:rustc-check-cfg=cfg(ferro_memory_diagnostics)");
    if std::env::var_os("DEP_FERROUI_RENDERING_CONTRACTS_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:rustc-cfg=ferro_memory_diagnostics");
    }
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "macos" && os != "ios" {
        return;
    }
    let target = std::env::var("TARGET").unwrap_or_default();
    let simulator = target.ends_with("-sim") || target.starts_with("x86_64-apple-ios");
    let mut build = cc::Build::new();
    build.file("native.m").flag("-fobjc-arc");
    if std::env::var_os("CARGO_FEATURE_METAL").is_some() {
        for file in ["metal.m", "metal.h", "shaders.metal"] {
            println!("cargo:rerun-if-changed={file}");
        }
        let source = std::fs::read_to_string("shaders.metal").unwrap();
        // A CRLF checkout must not leave a raw carriage return inside the C
        // string literal; lone CRs are line breaks too.
        let source = source.replace("\r\n", "\n").replace('\r', "\n");
        let escaped = source
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n\"\n\"");
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let mut header = format!("static const char *q_metal_source = \"{escaped}\";\n");
        let sdk = if os == "macos" {
            "macosx"
        } else if simulator {
            "iphonesimulator"
        } else {
            "iphoneos"
        };
        if let Some(rw_bytes) = compile_metallib(sdk, &out, "quartz_rw", false) {
            append_c_byte_array(&mut header, "q_metal_metallib_rw", &rw_bytes);
        } else {
            header.push_str("static const unsigned char q_metal_metallib_rw[1] = {0};\n");
            header.push_str("static const size_t q_metal_metallib_rw_len = 0;\n");
        }
        if let Some(sep_bytes) = compile_metallib(sdk, &out, "quartz_sep", true) {
            append_c_byte_array(&mut header, "q_metal_metallib_sep", &sep_bytes);
        } else {
            header.push_str("static const unsigned char q_metal_metallib_sep[1] = {0};\n");
            header.push_str("static const size_t q_metal_metallib_sep_len = 0;\n");
        }
        std::fs::write(out.join("metal_source.h"), header).unwrap();
        build
            .file("metal.m")
            .define("QUARTZ_METAL", None)
            .include(out);
        println!("cargo:rustc-link-lib=framework=Metal");
        // MPS is absent from the simulator SDK. Its blur path uses the same
        // Metal compute Gaussian implementation as general affine blur.
        if !simulator {
            println!("cargo:rustc-link-lib=framework=MetalPerformanceShaders");
        }
    }
    if std::env::var_os("CARGO_FEATURE_MEDIA_TEST_FIXTURES").is_some() {
        build.define("QUARTZ_MEDIA_TEST_FIXTURES", None);
        println!("cargo:rustc-link-lib=framework=CoreVideo");
        println!("cargo:rustc-link-lib=framework=IOSurface");
    }
    build.compile("ferroui_quartz");
    if os == "ios" {
        // @available guards need Clang's availability runtime even when Skia
        // is absent. Keep the universal archive for the final Apple linker.
        let runtime = if simulator {
            "clang_rt.iossim"
        } else {
            "clang_rt.ios"
        };
        let output = std::process::Command::new("clang")
            .arg(format!("--print-file-name=lib{runtime}.a"))
            .output()
            .expect("Xcode clang is required for Quartz on iOS");
        let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let path = std::path::Path::new(&path);
        assert!(
            output.status.success() && path.is_file(),
            "Missing iOS Clang runtime: {runtime}"
        );
        println!(
            "cargo:rustc-link-search=native={}",
            path.parent().unwrap().display()
        );
        println!("cargo:rustc-link-lib=static:-bundle={runtime}");
    }
    for framework in [
        "CoreFoundation",
        "CoreGraphics",
        "CoreText",
        "ImageIO",
        "Foundation",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

fn compile_metallib(sdk: &str, out: &std::path::Path, stem: &str, separate_destination: bool) -> Option<Vec<u8>> {
    let air = out.join(format!("{stem}.air"));
    let lib = out.join(format!("{stem}.metallib"));
    let mut cmd = std::process::Command::new("xcrun");
    cmd.args(["-sdk", sdk, "metal", "-c", "-Wno-everything"]);
    if sdk == "macosx" {
        cmd.arg("-mmacosx-version-min=11.0");
    } else if sdk == "iphonesimulator" {
        cmd.arg("-mios-simulator-version-min=14.0");
    } else {
        cmd.arg("-mios-version-min=14.0");
    }
    if separate_destination {
        cmd.arg("-DQUARTZ_SEPARATE_DESTINATION=1");
    }
    cmd.arg("shaders.metal").arg("-o").arg(&air);
    let compiled = cmd.output().ok()?;
    if !compiled.status.success() {
        return None;
    }
    let linked = std::process::Command::new("xcrun")
        .args(["-sdk", sdk, "metallib"])
        .arg(&air)
        .arg("-o")
        .arg(&lib)
        .output()
        .ok()?;
    if !linked.status.success() {
        return None;
    }
    std::fs::read(&lib).ok()
}

fn append_c_byte_array(header: &mut String, name: &str, bytes: &[u8]) {
    use std::fmt::Write;
    let _ = writeln!(header, "static const unsigned char {name}[] = {{");
    for chunk in bytes.chunks(16) {
        header.push_str("  ");
        for byte in chunk {
            let _ = write!(header, "0x{byte:02x},");
        }
        header.push('\n');
    }
    let _ = writeln!(header, "}};");
    let _ = writeln!(header, "static const size_t {name}_len = {};", bytes.len());
}
