//! Linker stripping and optional symbol export narrowing for `ferroui-host-capi`.
//!
//! Mirrors `src/FerroUI.CApi/build.rs` (#2258):
//! - On Apple targets, passes `-Wl,-x -Wl,-S` to the linker instead of relying on rustc's
//!   post-link `rust-objcopy` (which can drop 8-byte Mach-O `__LINKEDIT` string table padding).
//! - On Linux and Android ELF targets, passes `--strip-all` in `dist*` profiles and
//!   `--strip-debug` in `release*` profiles, plus `--gc-sections`.
//! - When `FERROUI_HOST_CAPI_EXPORT_LIST` (Apple), `FERROUI_HOST_CAPI_VERSION_SCRIPT` (ELF),
//!   or `FERROUI_HOST_CAPI_DEF_FILE` (MSVC) is supplied by `scripts/release/host_capi_package.py`,
//!   restricts dynamic exports strictly to `ferro_host_*` so LTO and the linker dead-strip
//!   all internal symbols.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=FERROUI_HOST_CAPI_EXPORT_LIST");
    println!("cargo::rerun-if-env-changed=FERROUI_HOST_CAPI_VERSION_SCRIPT");
    println!("cargo::rerun-if-env-changed=FERROUI_HOST_CAPI_DEF_FILE");

    cdylib_linker_strip_and_exports();
}

fn cdylib_linker_strip_and_exports() {
    let profile = std::env::var("PROFILE").unwrap_or_default();
    let vendor = std::env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default();
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if let Some(export_list) = std::env::var_os("FERROUI_HOST_CAPI_EXPORT_LIST") {
        if vendor == "apple" && !export_list.is_empty() {
            let p = std::path::PathBuf::from(&export_list);
            println!("cargo::rerun-if-changed={}", p.display());
            println!("cargo::rustc-cdylib-link-arg=-Wl,-exported_symbols_list,{}", p.display());
        }
    }
    if let Some(version_script) = std::env::var_os("FERROUI_HOST_CAPI_VERSION_SCRIPT") {
        if (os == "linux" || os == "android") && !version_script.is_empty() {
            let p = std::path::PathBuf::from(&version_script);
            println!("cargo::rerun-if-changed={}", p.display());
            println!("cargo::rustc-cdylib-link-arg=-Wl,--version-script={}", p.display());
        }
    }
    if let Some(def_file) = std::env::var_os("FERROUI_HOST_CAPI_DEF_FILE") {
        if os == "windows" && env == "msvc" && !def_file.is_empty() {
            let p = std::path::PathBuf::from(&def_file);
            println!("cargo::rerun-if-changed={}", p.display());
            println!("cargo::rustc-cdylib-link-arg=/DEF:{}", p.display());
        }
    }

    if profile != "release" {
        return;
    }

    if vendor == "apple" {
        println!("cargo::rustc-cdylib-link-arg=-Wl,-x");
        println!("cargo::rustc-cdylib-link-arg=-Wl,-S");
    } else if os == "linux" || os == "android" {
        let is_dist = std::env::var_os("OUT_DIR")
            .and_then(|out| {
                std::path::Path::new(&out)
                    .ancestors()
                    .nth(3)
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .map(|name| name == "dist" || name.starts_with("dist-"))
            })
            .unwrap_or(false);
        println!("cargo::rustc-cdylib-link-arg=-Wl,--gc-sections");
        if is_dist {
            println!("cargo::rustc-cdylib-link-arg=-Wl,--strip-all");
        } else {
            println!("cargo::rustc-cdylib-link-arg=-Wl,--strip-debug");
        }
    }
}
