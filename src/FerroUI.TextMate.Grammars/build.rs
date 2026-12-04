use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use flate2::{write::DeflateEncoder, Compression};

// The demo offers these four languages. HTML also includes the CSS grammar.
const EDITOR_DEMO_PACKAGES: &[&str] = &["csharp", "css", "html", "javascript", "rust"];

fn editor_demo_resource(name: &str) -> bool {
    let Some((package, _)) = name
        .strip_prefix("grammars/")
        .and_then(|path| path.split_once('/'))
    else {
        return true;
    };
    EDITOR_DEMO_PACKAGES.contains(&package)
}

fn visit(root: &Path, path: &Path, output: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(path)
        .expect("resource directory")
        .map(|e| e.expect("resource entry").path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            visit(root, &entry, output);
        } else if entry
            .extension()
            .is_some_and(|e| e == "json" || e == "code-snippets" || e == "tmLanguage")
        {
            output.push((
                entry
                    .strip_prefix(root)
                    .expect("resource path")
                    .to_string_lossy()
                    .replace('\\', "/"),
                entry,
            ));
        }
    }
}

fn compress_syntax(path: &Path, out_dir: &Path, index: usize) -> Option<(PathBuf, usize)> {
    let source = fs::read(path).expect("read bundled syntax");
    if source.len() < 8 * 1024 {
        return None;
    }
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&source).expect("compress bundled syntax");
    let compressed = encoder.finish().expect("finish syntax compression");
    if compressed.len() >= source.len() {
        return None;
    }
    let bundle = out_dir.join(format!("syntax-{index}.deflate"));
    fs::write(&bundle, compressed).expect("write compressed syntax");
    Some((bundle, source.len()))
}

fn main() {
    println!("cargo:rerun-if-changed=resources");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("output directory"));
    let root = manifest.join("resources");
    let mut resources = Vec::new();
    visit(&root, &root, &mut resources);
    // Cargo unifies features, so a host asking for the full bundle still gets it.
    if env::var_os("CARGO_FEATURE_EDITOR_DEMO").is_some()
        && env::var_os("CARGO_FEATURE_FULL_CATALOG").is_none()
    {
        resources.retain(|(name, _)| editor_demo_resource(name));
    }
    let mut generated = String::from(
        "/// Original, uncompressed resource texts.\npub static RESOURCES: &[(&str, &str)] = &[\n",
    );
    for (name, path) in &resources {
        generated.push_str(&format!(
            "({name:?}, include_str!({:?})),\n",
            path.to_string_lossy()
        ));
    }
    generated.push_str("];\n");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        generated.push_str(&format!(
            "static NATIVE_RESOURCES: [(&str, ResourceSource); {}] = [\n",
            resources.len()
        ));
        for (index, (name, path)) in resources.iter().enumerate() {
            // Catalog construction reads the manifests, configurations and
            // snippets. The registry loads each syntax only when needed.
            if name.contains("/syntaxes/") {
                if let Some((bundle, length)) = compress_syntax(path, &out_dir, index) {
                    generated.push_str(&format!(
                        "({name:?}, ResourceSource::Deflated {{ bytes: include_bytes!({:?}), length: {length}, text: OnceLock::new() }}),\n",
                        bundle.to_string_lossy()
                    ));
                    continue;
                }
            }
            generated.push_str(&format!(
                "({name:?}, ResourceSource::Plain(include_str!({:?}))),\n",
                path.to_string_lossy()
            ));
        }
        generated.push_str("];\n");
    }
    fs::write(out_dir.join("resources.rs"), generated).expect("write resource table");
}
