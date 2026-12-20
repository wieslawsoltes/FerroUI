// The build script of the crates with generated functions (`include!` in their `build.rs`).
//
// A library that calls a few of the thousands of functions compiles those only: `FERROUI_CAPI_FUNCTIONS` names files or folders (as
// `PATH` does), and a function stays when its name is in one of them. Without it the crate has all of them. The rest of the generated
// file, its structs and the conversions of enumerations, always stays.

fn names_in(path: &std::path::Path, names: &mut std::collections::HashSet<String>) {
    if path.is_dir() {
        let mut paths: Vec<_> = std::fs::read_dir(path).expect("a folder of FERROUI_CAPI_FUNCTIONS is read").map(|entry| entry.expect("an entry").path()).collect();
        paths.sort();
        paths.iter().for_each(|path| names_in(path, names));
        return;
    }
    println!("cargo::rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(path).expect("a file of FERROUI_CAPI_FUNCTIONS is read");
    names.extend(text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|word| word.starts_with("ferro_")).map(str::to_owned));
}

/// The name of the function whose first line this is.
fn function_of(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("pub extern \"C\" fn ").or_else(|| line.strip_prefix("pub unsafe extern \"C\" fn "))?;
    rest.split('(').next()
}

fn select(source: &str, names: &std::collections::HashSet<String>) -> String {
    let mut out = String::with_capacity(source.len() / 4);
    // The documentation and the attributes of the item that follows.
    let mut above = String::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if line.starts_with("//!") {
            continue;
        }
        if line.starts_with("///") || line.starts_with("#[") {
            above.push_str(line);
            above.push('\n');
            continue;
        }
        let keeps = function_of(line).is_none_or(|name| names.contains(name));
        if keeps {
            out.push_str(&above);
            out.push_str(line);
            out.push('\n');
        }
        above.clear();
        if function_of(line).is_none() || line.ends_with('}') {
            continue;
        }
        for line in lines.by_ref() {
            if keeps {
                out.push_str(line);
                out.push('\n');
            }
            if line == "}" {
                break;
            }
        }
    }
    out
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg(selected_functions)");
    println!("cargo::rerun-if-env-changed=FERROUI_CAPI_FUNCTIONS");
    println!("cargo::rerun-if-changed=generated.rs");
    println!("cargo::rerun-if-changed=../FerroUI.CApi/selected_functions.rs");
    let Some(paths) = std::env::var_os("FERROUI_CAPI_FUNCTIONS").filter(|paths| !paths.is_empty()) else {
        return;
    };
    let mut names = std::collections::HashSet::new();
    std::env::split_paths(&paths).for_each(|path| names_in(&path, &mut names));
    let source = std::fs::read_to_string("generated.rs").expect("the generated functions are read");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("generated.rs"), select(&source, &names)).expect("the selected functions are written");
    println!("cargo::rustc-cfg=selected_functions");
}
