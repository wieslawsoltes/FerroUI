//! The crates of the workspace: which ones are public (published, with a library), where their
//! library starts, and their features.

use std::path::{Path, PathBuf};

/// Why a member of the workspace has no items in the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// `publish = false`: a test, a sample, a benchmark or a tool.
    Unpublished,
    /// No library target: a program.
    NoLibrary,
    /// A procedural macro crate: its public API is macros, which run in the compiler.
    ProcMacro,
}

impl Skipped {
    pub fn reason(&self) -> &'static str {
        match self {
            Skipped::Unpublished => "not published (publish = false)",
            Skipped::NoLibrary => "no library target",
            Skipped::ProcMacro => "a procedural macro crate: its API runs in the compiler",
        }
    }
}

/// A member of the workspace.
#[derive(Clone, Debug)]
pub struct CrateInfo {
    /// The package name (`ferroui-base`).
    pub package: String,
    /// The name of the library in paths (`ferroui_base`).
    pub ident: String,
    /// The directory of the member, relative to the root, with `/`.
    pub dir: String,
    /// The first file of the library, absolute.
    pub lib: Option<PathBuf>,
    /// The features of the package, sorted.
    pub features: Vec<String>,
    /// Set when the crate has no items in the model.
    pub skipped: Option<Skipped>,
}

impl CrateInfo {
    pub fn is_public(&self) -> bool {
        self.skipped.is_none()
    }
}

fn read_toml(path: &Path) -> Result<toml::Table, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    text.parse::<toml::Table>()
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The members of the workspace at `root`, in the order of the `members` list (a `dir/*` entry
/// lists the directories under `dir` that have a manifest, sorted).
pub fn discover(root: &Path) -> Result<Vec<CrateInfo>, String> {
    let manifest = read_toml(&root.join("Cargo.toml"))?;
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(|members| members.as_array())
        .ok_or("the root manifest has no workspace members")?;
    let mut dirs = Vec::new();
    for member in members.iter().filter_map(|member| member.as_str()) {
        if let Some(parent) = member.strip_suffix("/*") {
            let mut found: Vec<String> = std::fs::read_dir(root.join(parent))
                .map_err(|error| format!("{parent}: {error}"))?
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().join("Cargo.toml").is_file())
                .map(|entry| format!("{parent}/{}", entry.file_name().to_string_lossy()))
                .collect();
            found.sort();
            dirs.extend(found);
        } else if let Some((parent, child)) = member.split_once("/*/") {
            let mut found: Vec<String> = std::fs::read_dir(root.join(parent))
                .map_err(|error| format!("{parent}: {error}"))?
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().join(child).join("Cargo.toml").is_file())
                .map(|entry| format!("{parent}/{}/{child}", entry.file_name().to_string_lossy()))
                .collect();
            found.sort();
            dirs.extend(found);
        } else {
            dirs.push(member.to_string());
        }
    }
    let mut crates = Vec::new();
    for dir in dirs {
        let path = root.join(&dir);
        let manifest = read_toml(&path.join("Cargo.toml"))?;
        let Some(package) = manifest
            .get("package")
            .and_then(|package| package.as_table())
        else {
            continue;
        };
        let Some(name) = package.get("name").and_then(|name| name.as_str()) else {
            continue;
        };
        let lib = manifest.get("lib").and_then(|lib| lib.as_table());
        let ident = lib
            .and_then(|lib| lib.get("name"))
            .and_then(|name| name.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| name.replace('-', "_"));
        let lib_path = match lib
            .and_then(|lib| lib.get("path"))
            .and_then(|path| path.as_str())
        {
            Some(file) => Some(path.join(file)),
            None => Some(path.join("src").join("lib.rs")).filter(|file| file.is_file()),
        };
        let mut features: Vec<String> = manifest
            .get("features")
            .and_then(|features| features.as_table())
            .map(|features| features.keys().cloned().collect())
            .unwrap_or_default();
        features.sort();
        let publish = package
            .get("publish")
            .and_then(|publish| publish.as_bool())
            .unwrap_or(true);
        let proc_macro = lib
            .and_then(|lib| lib.get("proc-macro"))
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let skipped = if !publish {
            Some(Skipped::Unpublished)
        } else if lib_path.is_none() {
            Some(Skipped::NoLibrary)
        } else if proc_macro {
            Some(Skipped::ProcMacro)
        } else {
            None
        };
        crates.push(CrateInfo {
            package: name.to_string(),
            ident,
            dir,
            lib: lib_path,
            features,
            skipped,
        });
    }
    Ok(crates)
}

/// The root of the workspace this tool is built in: three levels above its manifest.
pub fn default_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
