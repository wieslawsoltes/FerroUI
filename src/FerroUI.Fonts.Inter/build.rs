//! Writes the table of the embedded font files (`$OUT_DIR/assets.rs`), and with the feature
//! `separate-assets` in a build for the browser writes the files for the site instead (#1549,
//! item 1).
//!
//! The weights: Regular, Medium, SemiBold and Bold always; Thin and Light with the feature
//! `all-weights` (a default feature, so an application that turns the default features off has
//! the four standard weights, about 0.62 MB less).
//!
//! `separate-assets` (a build for `wasm32-unknown-emscripten` only; elsewhere the files stay
//! embedded): each file is copied to `$OUT_DIR/browser-site/assets/FerroUI.Fonts.Inter/Assets/`,
//! which `scripts/build-browser.sh` puts in the site, with the list of the files
//! `assets/FerroUI.Fonts.Inter.json` (the format of the asset lists of the site,
//! `scripts/browser/module-sizes.mjs`; `"loader": true`). The build script of the site names the
//! files in the host page (`<meta name="ferroui-assets">`), and the loader of the module
//! (`scripts/browser/threads/ferroui-loader.js`) fetches them while the module downloads and
//! registers them with the asset loader of the module before `createRuntime` resolves, so before
//! the application starts. The module carries none of the 1.88 MB of the six faces.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const ASSEMBLY_NAME: &str = "FerroUI.Fonts.Inter";

/// The faces, by file name, and whether they are standard weights.
const FACES: &[(&str, bool)] = &[
    ("Inter-Bold.ttf", true),
    ("Inter-Light.ttf", false),
    ("Inter-Medium.ttf", true),
    ("Inter-Regular.ttf", true),
    ("Inter-SemiBold.ttf", true),
    ("Inter-Thin.ttf", false),
];

fn write_if_changed(path: &PathBuf, bytes: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::create_dir_all(path.parent().expect("a parent")).expect("create the directory");
        fs::write(path, bytes).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    }
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let all_weights = env::var_os("CARGO_FEATURE_ALL_WEIGHTS").is_some();
    let separate = env::var_os("CARGO_FEATURE_SEPARATE_ASSETS").is_some()
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("emscripten");

    let faces: Vec<&str> =
        FACES.iter().filter(|(_, standard)| *standard || all_weights).map(|(name, _)| *name).collect();
    let site = out_dir.join("browser-site");
    let mut table = String::from("pub(crate) static ASSETS: &[(&str, &[u8])] = &[\n");
    let mut files = Vec::new();
    for name in &faces {
        let path = manifest.join("Assets").join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        let asset = format!("/Assets/{name}");
        if separate {
            let bytes = fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            write_if_changed(&site.join("assets").join(ASSEMBLY_NAME).join("Assets").join(name), &bytes);
            files.push((asset, bytes.len()));
        } else {
            writeln!(table, "    ({asset:?}, include_bytes!({:?})),", path.display().to_string()).expect("write");
        }
    }
    table.push_str("];\n");
    write_if_changed(&out_dir.join("assets.rs"), table.as_bytes());

    if separate {
        // The asset list of the site: every file is a start-up file, which the loader registers.
        let mut json = format!("{{\n  \"assembly\": \"{ASSEMBLY_NAME}\",\n  \"directory\": \"assets/{ASSEMBLY_NAME}\",\n  \"loader\": true,\n  \"files\": {{");
        for (index, (asset, size)) in files.iter().enumerate() {
            let separator = if index == 0 { "" } else { "," };
            write!(json, "{separator}\n    \"{asset}\": {size}").expect("write");
        }
        json.push_str("\n  },\n  \"startup\": [");
        for (index, (asset, _)) in files.iter().enumerate() {
            let separator = if index == 0 { "" } else { "," };
            write!(json, "{separator}\n    \"{asset}\"").expect("write");
        }
        json.push_str("\n  ],\n  \"pages\": {}\n}\n");
        write_if_changed(&site.join("assets").join(format!("{ASSEMBLY_NAME}.json")), json.as_bytes());
    } else if site.exists() {
        // A build that embeds the files leaves nothing for the site.
        fs::remove_dir_all(&site).unwrap_or_else(|e| panic!("cannot remove {}: {e}", site.display()));
    }
}
