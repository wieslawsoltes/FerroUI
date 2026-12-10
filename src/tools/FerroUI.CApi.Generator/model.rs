//! The files of model format 2 this tool writes: one file per public crate
//! (`bindings/model/crates/<crate>.json`) with the items of its API, the ID tables
//! (`bindings/model/ids/`), and the summary that `scripts/generate_api_model.py` reads to compose
//! the main file of the model (`bindings/model/ferroui-api.json`).

use crate::api::Workspace;
use crate::facts::Facts;
use crate::ids::{item_id, IdTable};
use crate::items::HAND_WRITTEN_CRATE;
use crate::items::{crate_items, value_structs, ApiItem, Status};
use crate::json::Json;
use crate::shims::{areas_json, generate, Generated};
use crate::workspace::{discover, CrateInfo};
use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Counts by name (of a status or a kind).
pub type Counts = BTreeMap<&'static str, usize>;

/// The version of the format of the model.
pub const MODEL_FORMAT: i64 = 2;

/// The items of every public crate, with their IDs.
pub struct Extraction {
    pub members: Vec<CrateInfo>,
    pub workspace: Workspace,
    /// The items of each crate of [`Workspace::crates`], with their model IDs.
    pub items: Vec<Vec<(i64, ApiItem)>>,
    pub crate_ids: Vec<u32>,
    /// The files to write: path relative to the root, and text.
    pub files: Vec<(String, String)>,
    pub notes: Vec<String>,
    /// The generated functions of the areas.
    pub generated: Generated,
}

fn read_optional(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Extracts the API of every public crate of the workspace at `root`.
pub fn extract(root: &Path) -> Result<Extraction, String> {
    let members = discover(root)?;
    let workspace = Workspace::load(&members);
    let values = value_structs(&workspace);
    let ids_dir = root.join("bindings/model/ids");
    let mut crate_table = IdTable::parse(
        read_optional(&ids_dir.join("crates.txt")).as_deref(),
        "The stable IDs of the crates of the API model (append-only; written by ferroui-capi-gen).",
    );
    let mut items = Vec::new();
    let mut crate_ids = Vec::new();
    let mut files = Vec::new();
    let mut notes = Vec::new();
    for (index, api) in workspace.crates.iter().enumerate() {
        let ident = &api.info.ident;
        let crate_id = crate_table.id(ident);
        let table_path = ids_dir.join(format!("{ident}.txt"));
        let mut table = IdTable::parse(
            read_optional(&table_path).as_deref(),
            &format!("The stable IDs of the items of `{ident}` (append-only; written by ferroui-capi-gen)."),
        );
        let crate_items = crate_items(&workspace, index, &values);
        let with_ids: Vec<(i64, ApiItem)> = crate_items
            .into_iter()
            .map(|item| (item_id(crate_id, table.id(&item.key())), item))
            .collect();
        notes.extend(table.notes.iter().map(|note| format!("{ident}: {note}")));
        notes.extend(
            api.code
                .warnings
                .iter()
                .map(|warning| format!("{ident}: {warning}")),
        );
        files.push((format!("bindings/model/ids/{ident}.txt"), table.text()));
        crate_ids.push(crate_id);
        items.push(with_ids);
    }
    notes.extend(crate_table.notes.iter().cloned());
    files.push((
        "bindings/model/ids/crates.txt".to_string(),
        crate_table.text(),
    ));
    // The typed functions of the areas (#2096): their files, and the status of what they cover.
    let hand_written = hand_written_names(root, &workspace, &items);
    // The routed events of the classes, with the IDs the generic calls give them.
    let events = Facts::read(root)?.routed_events();
    let event_ids: HashMap<String, i64> = read_optional(&ids_dir.join("events.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(id, name)| Some((name.to_string(), id.parse().ok()?)))
        .collect();
    let generated = generate(
        &workspace,
        &mut items,
        &values,
        &hand_written,
        &events,
        &event_ids,
    );
    files.extend(generated.files.iter().cloned());
    let mut extraction = Extraction {
        members,
        workspace,
        generated,
        items,
        crate_ids,
        files,
        notes,
    };
    for index in 0..extraction.workspace.crates.len() {
        let text = extraction.crate_file(index).lines();
        let ident = extraction.workspace.crates[index].info.ident.clone();
        extraction
            .files
            .push((format!("bindings/model/crates/{ident}.json"), text));
    }
    Ok(extraction)
}

impl Extraction {
    /// The file of a crate.
    fn crate_file(&self, index: usize) -> Json {
        let api = &self.workspace.crates[index];
        let reexports: Vec<Json> = api
            .reexports
            .iter()
            .map(|(path, target)| Json::object().with("path", path).with("target", target))
            .collect();
        Json::object()
            .with("format", MODEL_FORMAT)
            .with(
                "generated_by",
                "ferroui-capi-gen extract (src/tools/FerroUI.CApi.Generator)",
            )
            .with("crate", &api.info.ident)
            .with("package", &api.info.package)
            .with("id", i64::from(self.crate_ids[index]))
            .with("dir", &api.info.dir)
            .with("features", api.info.features.clone())
            .with("counts", self.counts(index))
            .with("reexports", Json::Array(reexports))
            .with(
                "items",
                Json::Array(
                    self.items[index]
                        .iter()
                        .map(|(id, item)| item.to_json(*id))
                        .collect(),
                ),
            )
    }

    /// The number of items of a crate by status of the ABI.
    pub fn counts(&self, index: usize) -> Json {
        let mut counts = Json::object().with("items", self.items[index].len());
        for status in Status::ALL {
            counts.set(
                status.name(),
                self.items[index]
                    .iter()
                    .filter(|(_, item)| item.status == status)
                    .count(),
            );
        }
        counts
    }

    /// The totals over every crate, by status and by kind.
    pub fn totals(&self) -> (Counts, BTreeMap<&'static str, Counts>) {
        let mut by_status = BTreeMap::new();
        let mut by_kind: BTreeMap<&'static str, BTreeMap<&'static str, usize>> = BTreeMap::new();
        for items in &self.items {
            for (_, item) in items {
                *by_status.entry(item.status.name()).or_insert(0) += 1;
                *by_kind
                    .entry(item.kind)
                    .or_default()
                    .entry(item.status.name())
                    .or_insert(0) += 1;
            }
        }
        (by_status, by_kind)
    }

    /// The summary `scripts/generate_api_model.py` reads: the crates (with their files and
    /// counts), the coverage, the fingerprint of the ID tables and the facts of the object model.
    pub fn summary(&self, facts: &Facts) -> Json {
        let crates: Vec<Json> = self
            .members
            .iter()
            .map(|member| {
                let index = self
                    .workspace
                    .crate_index(&member.ident)
                    .filter(|_| member.is_public());
                let mut entry = Json::object()
                    .with("name", &member.ident)
                    .with("package", &member.package)
                    .with("dir", &member.dir);
                match index {
                    Some(index) => {
                        entry.set("id", i64::from(self.crate_ids[index]));
                        entry.set("file", format!("crates/{}.json", member.ident));
                        entry.set("counts", self.counts(index));
                    }
                    None => entry.set(
                        "skipped",
                        member
                            .skipped
                            .as_ref()
                            .map(|skipped| skipped.reason())
                            .unwrap_or("its library was not found"),
                    ),
                }
                entry
            })
            .collect();
        let (by_status, _) = self.totals();
        let mut coverage = Json::object();
        let mut total = 0;
        for status in Status::ALL {
            let count = by_status.get(status.name()).copied().unwrap_or(0);
            total += count;
            coverage.set(status.name(), count);
        }
        coverage.set("items", total);
        let tables: String = self
            .files
            .iter()
            .filter(|(path, _)| path.starts_with("bindings/model/ids/"))
            .map(|(_, text)| text.as_str())
            .collect();
        Json::object()
            .with("areas", areas_json(&self.generated))
            .with("crates", Json::Array(crates))
            .with("coverage", coverage)
            .with("model_fingerprint", fnv1a(&tables))
            .with("facts", facts.to_json())
    }

    /// Compares the files with the ones on disk, or writes them; also removes the crate files of
    /// crates that are gone. Returns the paths that were (or would be) changed.
    pub fn write(&self, root: &Path, check: bool) -> Result<Vec<String>, String> {
        let mut changed = Vec::new();
        for (relative, text) in &self.files {
            let path = root.join(relative);
            if read_optional(&path).as_deref() == Some(text.as_str()) {
                continue;
            }
            changed.push(relative.clone());
            if !check {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| format!("{}: {error}", parent.display()))?;
                }
                std::fs::write(&path, text)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            }
        }
        let crates_dir = root.join("bindings/model/crates");
        if let Ok(entries) = std::fs::read_dir(&crates_dir) {
            let kept: Vec<PathBuf> = self
                .files
                .iter()
                .map(|(relative, _)| root.join(relative))
                .collect();
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                    && !kept.contains(&path)
                {
                    changed.push(format!(
                        "bindings/model/crates/{}",
                        entry.file_name().to_string_lossy()
                    ));
                    if !check {
                        std::fs::remove_file(&path)
                            .map_err(|error| format!("{}: {error}", path.display()))?;
                    }
                }
            }
        }
        Ok(changed)
    }
}

/// The names the generator never emits: the functions, types and constants of the hand-written
/// ABI (`ferroui-capi`), and those `bindings/model/hand-written.json` lists (#2109).
fn hand_written_names(
    root: &Path,
    workspace: &Workspace,
    items: &[Vec<(i64, ApiItem)>],
) -> HashSet<String> {
    let mut names = HashSet::new();
    if let Some(krate) = workspace.crate_index(HAND_WRITTEN_CRATE) {
        for (_, item) in &items[krate] {
            if item.name.starts_with("ferro_")
                || item.name.starts_with("Ferro")
                || item.name.starts_with("FERRO_")
            {
                names.insert(item.name.clone());
            }
        }
    }
    if let Some(text) = read_optional(&root.join("bindings/model/hand-written.json")) {
        for part in text.split('"') {
            if (part.starts_with("ferro_")
                || part.starts_with("Ferro")
                || part.starts_with("FERRO_"))
                && part
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                names.insert(part.to_string());
            }
        }
    }
    names
}

/// The FNV-1a hash of `text` as a signed 64-bit integer (the fingerprints of the model).
pub fn fnv1a(text: &str) -> i64 {
    let mut value: u64 = 0xCBF2_9CE4_8422_2325;
    for byte in text.bytes() {
        value = (value ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
    }
    value as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_is_the_one_of_the_python_scripts() {
        // python3 -c 'import ferroui_selection as s; print(s.fnv1a(""))'
        assert_eq!(fnv1a(""), -3750763034362895579);
    }
}
