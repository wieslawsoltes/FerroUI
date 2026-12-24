//! Hands the type models of the dependencies (`DEP_<LINKS>_XAMLMETA`: the base crate, the controls
//! and the Fluent theme with its units) to the test that writes the class entries
//! (`tests/types_tests.rs`), as `FERROUI_CAPI_XAMLMETA`, a list of paths in the form of `PATH`.
//!
//! It also writes the selection of the function table (`api_table_selection.rs` in `OUT_DIR`, #2111):
//! every call, or the calls a library for one application lists in the file `FERROUI_CAPI_TABLE`
//! names (`scripts/capi/app_library.py`), and the groups of calls of that library
//! (`FERROUI_CAPI_GROUPS`).

fn main() {
    let mut paths: Vec<(String, std::ffi::OsString)> = std::env::vars_os()
        .filter_map(|(name, path)| {
            let name = name.into_string().ok()?;
            (name.starts_with("DEP_") && name.ends_with("_XAMLMETA")).then_some((name, path))
        })
        .collect();
    paths.sort();
    let joined = std::env::join_paths(paths.into_iter().map(|(_, path)| path)).unwrap_or_default();
    println!("cargo::rustc-env=FERROUI_CAPI_XAMLMETA={}", joined.to_string_lossy());
    println!("cargo::rerun-if-changed=build.rs");
    table_selection();
    event_selection();
    cdylib_linker_strip();
}

/// Writes `api_event_selection.rs`: `SELECTED_EVENTS`, the `(ids, packed_names)` of the events a
/// library for one application selects (`FERROUI_CAPI_EVENTS`, #2242), or `None` when not set.
fn event_selection() {
    println!("cargo::rerun-if-env-changed=FERROUI_CAPI_EVENTS");
    let mut code = String::from("// Written by build.rs: the selected events of the library (#2242).\n\n");
    match std::env::var_os("FERROUI_CAPI_EVENTS") {
        Some(path) => {
            println!("cargo::rerun-if-changed={}", std::path::Path::new(&path).display());
            let text = std::fs::read_to_string(&path).expect("the file FERROUI_CAPI_EVENTS names is read");
            let mut ids = Vec::new();
            let mut names = Vec::new();
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let id: u16 = parts.next().expect("event id").parse().expect("event id is u16");
                assert!(id > 0, "event id must be positive");
                let name = parts.next().expect("event name");
                assert!(!name.contains('\n'), "event name must not contain newline");
                ids.push(id.to_string());
                names.push(name.to_owned());
            }
            let packed = names.join("\n");
            code.push_str(&format!(
                "#[allow(dead_code)]\npub(crate) const SELECTED_EVENTS: Option<(&[u16], &str)> = Some((&[{}], {packed:?}));\n",
                ids.join(", ")
            ));
        }
        None => {
            code.push_str("#[allow(dead_code)]\npub(crate) const SELECTED_EVENTS: Option<(&[u16], &str)> = None;\n");
        }
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("api_event_selection.rs"), code).expect("api_event_selection.rs is written");
}

/// Hands cdylib stripping to the linker instead of rustc's post-link `rust-objcopy` (#2258).
///
/// On Apple targets `rust-objcopy` drops the 8-byte alignment padding before the Mach-O
/// `__LINKEDIT` string table when the indirect symbol count is odd, which macOS 27's `ld` and
/// `dyld` refuse. Passing `-Wl,-x -Wl,-S` to the Apple linker keeps the stripped size with an
/// aligned string table. On Linux ELF, pass `--strip-all` in `dist*` profiles and `--strip-debug`
/// in `release*` profiles so the workspace `strip = "none"` override preserves Linux stripping.
fn cdylib_linker_strip() {
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    let vendor = std::env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default();
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if vendor == "apple" {
        println!("cargo::rustc-cdylib-link-arg=-Wl,-x");
        println!("cargo::rustc-cdylib-link-arg=-Wl,-S");
    } else if os == "linux" {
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
        if is_dist {
            println!("cargo::rustc-cdylib-link-arg=-Wl,--strip-all");
        } else {
            println!("cargo::rustc-cdylib-link-arg=-Wl,--strip-debug");
        }
    }
}

/// Writes `api_table_selection.rs`: `selected(name)`, whether a call is an entry of the function
/// table, and `GROUPS`, the groups of calls of a library for one application.
fn table_selection() {
    println!("cargo::rerun-if-env-changed=FERROUI_CAPI_TABLE");
    println!("cargo::rerun-if-env-changed=FERROUI_CAPI_GROUPS");
    let mut code = String::from("// Written by build.rs: the selection of the function table.\n\n");
    match std::env::var_os("FERROUI_CAPI_TABLE") {
        Some(path) => {
            println!("cargo::rerun-if-changed={}", std::path::Path::new(&path).display());
            let text = std::fs::read_to_string(&path).expect("the file FERROUI_CAPI_TABLE names is read");
            let names: Vec<String> = text.split_whitespace().map(|name| format!("{name:?}")).collect();
            code.push_str(&format!(
                "/// Whether `name` is an entry of the table: a call of the selection.\n\
                 pub(crate) const fn selected(name: &str) -> bool {{\n\
                 \x20   const NAMES: &[&str] = &[{}];\n\
                 \x20   let mut index = 0;\n\
                 \x20   while index < NAMES.len() {{\n\
                 \x20       if equal(NAMES[index].as_bytes(), name.as_bytes()) {{\n\
                 \x20           return true;\n\
                 \x20       }}\n\
                 \x20       index += 1;\n\
                 \x20   }}\n\
                 \x20   false\n\
                 }}\n\n\
                 const fn equal(a: &[u8], b: &[u8]) -> bool {{\n\
                 \x20   if a.len() != b.len() {{\n\
                 \x20       return false;\n\
                 \x20   }}\n\
                 \x20   let mut index = 0;\n\
                 \x20   while index < a.len() {{\n\
                 \x20       if a[index] != b[index] {{\n\
                 \x20           return false;\n\
                 \x20       }}\n\
                 \x20       index += 1;\n\
                 \x20   }}\n\
                 \x20   true\n\
                 }}\n\n",
                names.join(", ")
            ));
        }
        None => code.push_str(
            "/// Whether `name` is an entry of the table: every call of the library.\n\
             pub(crate) const fn selected(_name: &str) -> bool {\n\
             \x20   true\n\
             }\n\n",
        ),
    }
    let groups = std::env::var("FERROUI_CAPI_GROUPS").ok().map(|groups| {
        let names: Vec<String> =
            groups.split([',', ' ']).filter(|name| !name.is_empty()).map(|name| format!("{name:?}")).collect();
        format!("Some(&[{}])", names.join(", "))
    });
    code.push_str(&format!(
        "/// The groups of calls of a library for one application; `None` for every group.\n\
         pub(crate) const GROUPS: Option<&[&str]> = {};\n",
        groups.as_deref().unwrap_or("None")
    ));
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("api_table_selection.rs"), code).expect("api_table_selection.rs is written");
}
