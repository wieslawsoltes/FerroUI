use std::env;

// Cargo content stamp for audited native packages; no runtime compatibility layer.
fn main() {
    println!("cargo::rerun-if-env-changed=FERRORIBBON_BUILD_FINGERPRINT");
    if let Ok(value) = std::env::var("FERRORIBBON_BUILD_FINGERPRINT") {
        assert!(
            value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid package source fingerprint"
        );
        println!("cargo::rustc-env=FERRORIBBON_BUILD_FINGERPRINT={value}");
    }
    println!("cargo::rerun-if-changed=build.rs");
    // The browser uses its own Intl (browser_text.js); macOS and Windows link the system ICU.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        configure_linux_icu();
    }
}

fn configure_linux_icu() {
    println!("cargo::rerun-if-changed=linux_icu.c");
    let icu = pkg_config::Config::new()
        .probe("icu-i18n")
        .expect("install the target's ICU development package and pkg-config");
    let mut shim = cc::Build::new();
    shim.includes(icu.include_paths).file("linux_icu.c");
    for (name, value) in &icu.defines {
        shim.define(name, value.as_deref());
    }
    shim.compile("ferroribbon_linux_icu");
}
