use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() != Ok("apple") || env::var_os("DOCS_RS").is_some() {
        return;
    }
    println!("cargo:rerun-if-changed=shader_libraries.m");
    cc::Build::new()
        .file("shader_libraries.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .flag("-fvisibility=hidden")
        .compile("ferroui_metal_shader_libraries");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
