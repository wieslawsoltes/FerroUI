//! Build script of `ferroui-themes-winui-rust`.
//!
//! By default (`not(feature = "compiled-xaml")`), the crate compiles its Rust modules in
//! `rust_theme/` directly without invoking the XAML compiler: this script only exports the type
//! model of the crate together with the checked-in `compiled_xaml.xamlmeta` unit graph so
//! downstream applications can still trim theme units (#568, #988).
//!
//! With `--features compiled-xaml`, the script reads `rust_theme/` back into XAML documents via
//! `build_rust_theme.rs` and hands them to `ferroui-build` to compile into
//! `$OUT_DIR/xaml/compiled_xaml.rs`.

#[cfg(feature = "compiled-xaml")]
mod build_rust_theme;

fn main() {
    #[cfg(not(feature = "compiled-xaml"))]
    {
        ferroui_build::Build::from_env()
            .type_system(ferroui_build::TypeSystem::Model)
            .export_metadata()
            .checked_in_metadata("compiled_xaml.xamlmeta")
            .run();
    }

    #[cfg(feature = "compiled-xaml")]
    run_compiled_xaml();
}

#[cfg(feature = "compiled-xaml")]
fn rerun_tree(directory: &std::path::Path) {
    println!("cargo::rerun-if-changed={}", directory.display());
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            rerun_tree(&path);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }
}

#[cfg(feature = "compiled-xaml")]
fn run_compiled_xaml() {
    use ferroui_build_scan::export::dependencies_from_env;
    use ferroui_build_scan::model_set::ModelSet;
    use ferroui_build_scan::scanner::{scan_crate, ScanOptions};
    use ferroui_build_scan::xaml_metadata::XamlMetadata;
    use std::collections::HashMap;
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let rust_theme_dir = root.join("rust_theme");
    rerun_tree(&rust_theme_dir);

    let meta_path = root.join("compiled_xaml.xamlmeta");
    println!("cargo::rerun-if-changed={}", meta_path.display());
    let meta_text = fs::read_to_string(&meta_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", meta_path.display()));
    let metadata = XamlMetadata::parse(&meta_text)
        .unwrap_or_else(|e| panic!("cannot parse {}: {e}", meta_path.display()));

    let include_dialogs = env::var_os("CARGO_FEATURE_DIALOGS").is_some();
    let include_media = env::var_os("CARGO_FEATURE_MEDIA_CONTROLS").is_some();
    let mut feature_disabled: Vec<&str> = Vec::new();
    if !include_dialogs {
        feature_disabled.push("Controls/ManagedFileChooser.xaml");
    }
    if !include_media {
        feature_disabled.push("Controls/MediaTransportControls.xaml");
        feature_disabled.push("Controls/CameraCaptureUI.xaml");
    }

    let mut seen_docs = std::collections::HashSet::new();
    let doc_names: Vec<String> = metadata
        .theme_units
        .iter()
        .flat_map(|graph| graph.units.iter())
        .flat_map(|unit| unit.documents.iter())
        .filter(|name| !feature_disabled.contains(&name.as_str()) && seen_docs.insert((*name).clone()))
        .cloned()
        .collect();

    let units: HashMap<u32, String> = metadata
        .theme_units
        .iter()
        .flat_map(|graph| graph.units.iter())
        .filter_map(|unit| unit.documents.first().map(|document| (unit.index, document.clone())))
        .collect();

    let dep_paths = dependencies_from_env();
    let (mut all_models, _) = ModelSet::read(&dep_paths)
        .unwrap_or_else(|e| panic!("cannot read dependency type models: {e}"));
    let mut own_scan = scan_crate(&ScanOptions::new("ferroui_themes_winui_rust", root.join("lib.rs")));
    own_scan.model.name = "FerroUI.Themes.WinUI.Rust".to_string();
    all_models.push(own_scan.model);

    let documents = build_rust_theme::documents(&rust_theme_dir, &doc_names, all_models, &units)
        .unwrap_or_else(|e| panic!("the theme in Rust: {e}"));

    if env::var_os("FERROUI_RUST_THEME_DUMP").is_some() {
        let dump = out_dir.join("rust_theme_xaml");
        for (name, xaml) in &documents {
            let path = dump.join(name);
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, xaml);
        }
    }

    let doc_refs: Vec<(&str, &str)> = documents.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .compile_group(
            ferroui_build::XamlGroup::new("compiled_xaml")
                .documents(&doc_refs)
                .class_document("WinUITheme.xaml")
                .constructor(ferroui_build::ClassConstructor::ServiceProvider("with_registered_parts")),
        )
        .run();
}
