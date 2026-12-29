//! Build script of `ferroui-uwp`: runs the MicroCom generator over the
//! interface definition file of the crate (`interop/uwp.idl`) and writes the
//! bindings to `$OUT_DIR/uwp.rs`, which `interop/mod.rs` includes.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());

    let idl_path = manifest_dir.join("interop").join("uwp.idl");
    println!("cargo:rerun-if-changed={}", idl_path.display());
    let source =
        fs::read_to_string(&idl_path).unwrap_or_else(|e| panic!("{}: {e}", idl_path.display()));
    let parsed =
        microcom_codegen::parse(&source).unwrap_or_else(|e| panic!("{}:{e}", idl_path.display()));
    let bindings = microcom_codegen::rust::generate(&parsed, &Default::default())
        .unwrap_or_else(|e| panic!("{}: {e}", idl_path.display()));
    let generated = out_dir.join("uwp.rs");
    if fs::read_to_string(&generated).is_ok_and(|existing| existing == bindings) {
        return;
    }
    fs::write(&generated, bindings).unwrap_or_else(|e| panic!("{}: {e}", generated.display()));
}
