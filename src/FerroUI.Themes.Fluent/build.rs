//! Embeds the markup documents of the theme as assets.
//!
//! The counterpart of the resource items of the upstream project file:
//! every `.xaml` file under the crate directory.
//! The table is written to `$OUT_DIR/assets.rs` as `(rooted path, bytes)`
//! pairs and registered with the asset loader by `register_types()`, next
//! to the table of the documents `Controls/excluded.txt` leaves out of the
//! theme. Only the documents that are left out of the theme (not
//! compiled) are registered as assets: the compiled documents are answered
//! by the loader table of the compiled markup, as upstream's compiler
//! removes every compiled resource from the assembly. The table of every
//! document (`DOCUMENTS`) exists for the tests of the crate alone.
//!
//! It also compiles the documents of the theme (`ferroui_build::Build`
//! against the type models: the scan of the sources of this crate and the
//! models of the crates it is built on) and exports the description of the
//! compiled markup together with the type model of the crate to the build
//! scripts of the crates that depend on the theme, through the `links` key of
//! the manifest: the compiler of such a crate links an include of a document
//! of the theme through it and resolves the types of the theme against it
//! (docs/porting/xaml.md, 9.5.13, 9.6.3 and 9.7.3).

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Files of other projects that are assets of this one: (path relative to
/// the crate directory, rooted asset path).
const LINKED: &[(&str, &str)] = &[];

/// The list of the control theme documents that are embedded but not merged
/// into the theme yet.
const EXCLUDED_LIST: &str = "Controls/excluded.txt";

/// Directories of the crate that hold no assets.
const SKIPPED_DIRECTORIES: &[&str] = &["target", "tests", "examples"];

fn collect(root: &Path, directory: &Path, found: &mut Vec<(String, PathBuf)>) {
    println!("cargo::rerun-if-changed={}", directory.display());
    let mut entries: Vec<PathBuf> = fs::read_dir(directory)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", directory.display()))
        .map(|entry| entry.expect("directory entry").path())
        .collect();
    entries.sort();

    for path in entries {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if path.is_dir() {
            if !name.starts_with('.') && !(directory == root && SKIPPED_DIRECTORIES.contains(&name)) {
                collect(root, &path, found);
            }
        } else if path.extension().is_some_and(|extension| extension == "xaml") {
            let relative = path.strip_prefix(root).expect("a path under the crate directory");
            let parts: Vec<String> = relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            found.push((format!("/{}", parts.join("/")), path));
        }
    }
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("assets.rs");

    let mut assets = Vec::new();
    collect(&root, &root, &mut assets);
    for (relative, asset_path) in LINKED {
        let path = root.join(relative);
        println!("cargo::rerun-if-changed={}", path.display());
        assets.push(((*asset_path).to_string(), path));
    }
    assets.sort();

    // The control theme documents that are left out of the theme: `<file> | <missing types>` per line.
    let excluded_list = root.join(EXCLUDED_LIST);
    println!("cargo::rerun-if-changed={}", excluded_list.display());
    let mut excluded = Vec::new();
    for line in fs::read_to_string(&excluded_list).unwrap_or_default().lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (file, missing_types) = line.split_once('|').unwrap_or((line, ""));
        let asset_path = format!("/Controls/{}", file.trim());
        assert!(
            assets.iter().any(|(path, _)| *path == asset_path),
            "{EXCLUDED_LIST} names {asset_path}, which is not a document of the crate"
        );
        excluded.push((asset_path, missing_types.trim().to_string()));
    }

    // Optional managed dialogs control theme behind the default-on `dialogs` feature.
    let include_dialogs = env::var_os("CARGO_FEATURE_DIALOGS").is_some();
    let feature_disabled: &[&str] = if include_dialogs { &[] } else { &["/Controls/ManagedFileChooser.xaml"] };

    // The documents the compiled markup of the theme (`compiled_xaml.rs`) is generated from are not
    // registered: every document of the crate except the ones left out of the theme, which are not
    // compiled. Upstream's compiler removes every compiled resource from the assembly (`res.Remove()`
    // in `XamlCompilerTaskExecutor`) and answers a load by URI through the generated `!XamlLoader`
    // (`try_load` of `compiled_xaml.rs`).
    let compiled = |asset_path: &str| {
        !excluded.iter().any(|(path, _)| path == asset_path) && !feature_disabled.contains(&asset_path)
    };

    let mut text = String::from("#[cfg(not(test))]\npub(crate) static ASSETS: &[(&str, &[u8])] = &[\n");
    let mut documents = String::from("#[cfg(test)]\npub(crate) static DOCUMENTS: &[(&str, &[u8])] = &[\n");
    for (asset_path, path) in &assets {
        if feature_disabled.contains(&asset_path.as_str()) {
            continue;
        }
        let path = path.canonicalize().unwrap_or_else(|e| panic!("cannot resolve {}: {e}", path.display()));
        println!("cargo::rerun-if-changed={}", path.display());
        let entry = format!("    ({asset_path:?}, include_bytes!({:?})),\n", path.display().to_string());
        if !compiled(asset_path) {
            text.push_str(&entry);
        }
        documents.push_str(&entry);
    }
    text.push_str("];\n");
    documents.push_str("];\n");
    text.push_str(&documents);

    text.push_str("pub(crate) static EXCLUDED: &[ExcludedDocument] = &[\n");
    for (asset_path, missing_types) in &excluded {
        writeln!(text, "    ExcludedDocument {{ path: {asset_path:?}, missing_types: {missing_types:?} }},").expect("write");
    }
    text.push_str("];\n");

    // The compiled markup of the theme: the document of the class `FluentTheme` and every document it
    // includes, compiled as one group against the type models (the scan of the sources of this crate
    // and the models of the crates it is built on) into `$OUT_DIR/xaml/compiled_xaml.rs`, with the
    // `.xamlmeta` of the crate: its type model and its compiled documents, for the crates that
    // include them. The constructor is stated: the markup metadata of the theme declares `new()` next
    // to the constructor that takes the service provider, so the compiler would pick `new()`, and
    // upstream's class has the one constructor `FluentTheme(IServiceProvider? sp = null)`. It is the
    // constructor with the units the application registered (`with_registered_parts`, #568 step 3):
    // the loader table is reachable from `register_types()`, and the full constructor would keep
    // every unit.
    let documents: Vec<(String, String)> = assets
        .iter()
        .filter(|(asset_path, _)| compiled(asset_path))
        .map(|(asset_path, path)| {
            let mut text = fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            if asset_path == "/Controls/FluentControls.xaml" && !feature_disabled.is_empty() {
                let mut filtered = String::with_capacity(text.len());
                for line in text.split_inclusive('\n') {
                    let drop = feature_disabled.iter().any(|disabled| line.contains(disabled));
                    if !drop {
                        filtered.push_str(line);
                    }
                }
                text = filtered;
            }
            (asset_path.trim_start_matches('/').to_string(), text)
        })
        .collect();
    let documents: Vec<(&str, &str)> = documents.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    ferroui_build::Build::from_env()
        .type_system(ferroui_build::TypeSystem::Model)
        .compile_group(
            ferroui_build::XamlGroup::new("compiled_xaml")
                .documents(&documents)
                .class_document("FluentTheme.xaml")
                .constructor(ferroui_build::ClassConstructor::ServiceProvider("with_registered_parts")),
        )
        .run();

    // Written only when it changed, so that the crate is not rebuilt for nothing.
    if fs::read_to_string(&out).ok().as_deref() != Some(text.as_str()) {
        fs::write(&out, text).unwrap_or_else(|e| panic!("cannot write {}: {e}", out.display()));
    }
}
