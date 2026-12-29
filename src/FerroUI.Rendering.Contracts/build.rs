fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_MEMORY_DIAGNOSTICS").is_some() {
        println!("cargo:MEMORY_DIAGNOSTICS=1");
    }
}
