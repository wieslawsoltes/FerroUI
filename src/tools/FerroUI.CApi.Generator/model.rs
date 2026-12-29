//! The files of model format 2 this tool writes. Committed: the append-only ID tables of the
//! generated items (`bindings/model/ids/`), the files of the areas, and the summary that
//! `scripts/generate_api_model.py` reads to compose the main file of the model
//! (`bindings/model/ferroui-api.json`). On request (`--full-model <dir>`): one file per public
//! crate with every item of its API, its documentation and its file.

use crate::api::Workspace;
use crate::facts::Facts;
use crate::ids::{item_id, IdTable};
use crate::items::HAND_WRITTEN_CRATE;
use crate::items::{crate_items, opaque_types, value_structs, ApiItem, Status};
use crate::json::Json;
use crate::pure::PureFunction;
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
    /// The functions of the C structs that only compute, with their bodies.
    pub pure: Vec<PureFunction>,
}

fn read_optional(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Extracts the API of every public crate of the workspace at `root`.
///
/// Only what the generated ABI depends on is committed (#2107): the files of the areas, the
/// append-only ID tables of the items that are generated, and (through the summary) the main
/// file of the model. A change of a public item that is not part of the generated ABI, of its
/// documentation or of where it is written changes none of them. The model of every item, with
/// its documentation and file, is written on request ([`Extraction::write_full_model`]) for the
/// reference documentation and the coverage waves.
pub fn extract(root: &Path) -> Result<Extraction, String> {
    let members = discover(root)?;
    let workspace = Workspace::load(&members);
    let values = value_structs(&workspace);
    let opaques = opaque_types(&workspace, &values);
    let ids_dir = root.join("bindings/model/ids");
    let mut notes = Vec::new();
    let mut items: Vec<Vec<(i64, ApiItem)>> = Vec::new();
    for (index, api) in workspace.crates.iter().enumerate() {
        items.push(
            crate_items(&workspace, index, &values, &opaques)
                .into_iter()
                .map(|item| (0, item))
                .collect(),
        );
        notes.extend(
            api.code
                .warnings
                .iter()
                .map(|warning| format!("{}: {warning}", api.info.ident)),
        );
    }
    // Layer 0-1 contract crates extracted out of `ferroui-base` and `ferroui-controls` with full
    // `pub use` re-exports (Track 7 / Epic #1775). Fold re-exported items back into their parent
    // crate so every `FerroBase*` and `FerroControls*` C ABI function keeps its area, header, and
    // stable ID without exposing standalone-only items that the parent crate does not re-export.
    let base_idx = workspace.crate_index("ferroui_base");
    let controls_idx = workspace.crate_index("ferroui_controls");
    for sub_ident in [
        "ferroui_platform_core",
        "ferroui_geometry",
        "ferroui_graphics_contracts",
        "ferroui_rendering_contracts",
        "ferroui_windowing_contracts",
        "ferroui_accessibility_contracts",
        "ferroui_compositor",
    ] {
        let Some(sub_idx) = workspace.crate_index(sub_ident) else {
            continue;
        };
        let extracted = std::mem::take(&mut items[sub_idx]);
        let mut keep = Vec::new();
        for entry in extracted {
            if entry.1.path.starts_with("ferroui_base::") {
                if let Some(target) = base_idx {
                    items[target].push(entry);
                    continue;
                }
            } else if entry.1.path.starts_with("ferroui_controls::") {
                if let Some(target) = controls_idx {
                    items[target].push(entry);
                    continue;
                }
            }
            keep.push(entry);
        }
        items[sub_idx] = keep;
    }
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
    // The stable IDs of what the generated ABI exports: the crates that have generated items,
    // and those items.
    let mut crate_table = IdTable::parse(
        read_optional(&ids_dir.join("crates.txt")).as_deref(),
        "The stable IDs of the crates of the generated C ABI (append-only; written by ferroui-capi-gen).",
    );
    let mut files = Vec::new();
    let mut crate_ids = vec![0; workspace.crates.len()];
    for (index, api) in workspace.crates.iter().enumerate() {
        if !items[index]
            .iter()
            .any(|(_, item)| item.status == Status::Generated)
        {
            continue;
        }
        let ident = &api.info.ident;
        let crate_id = crate_table.id(ident);
        crate_ids[index] = crate_id;
        let mut table = IdTable::parse(
            read_optional(&ids_dir.join(format!("{ident}.txt"))).as_deref(),
            &format!("The stable IDs of the generated items of `{ident}` (append-only; written by ferroui-capi-gen)."),
        );
        for (id, item) in items[index].iter_mut() {
            if item.status == Status::Generated {
                *id = item_id(crate_id, table.id(&item.key()));
            }
        }
        notes.extend(table.notes.iter().map(|note| format!("{ident}: {note}")));
        files.push((format!("bindings/model/ids/{ident}.txt"), table.text()));
    }
    notes.extend(crate_table.notes.iter().cloned());
    files.push((
        "bindings/model/ids/crates.txt".to_string(),
        crate_table.text(),
    ));
    files.extend(generated.files.iter().cloned());
    let exported: HashSet<&str> = items
        .iter()
        .flatten()
        .filter(|(_, item)| item.status == Status::Generated)
        .map(|(_, item)| item.path.as_str())
        .collect();
    let pure = crate::pure::read(&workspace, &values, &generated.by_value, &exported);
    Ok(Extraction {
        members,
        workspace,
        generated,
        pure,
        items,
        crate_ids,
        files,
        notes,
    })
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
            .with_some(
                "id",
                (self.crate_ids[index] != 0).then(|| i64::from(self.crate_ids[index])),
            )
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
            .with("pure", crate::pure::to_json(&self.pure))
            .with("facts", facts.to_json())
    }

    /// Writes the model of every item of every public crate, with its documentation and file
    /// (`<directory>/<crate>.json`): not committed, for the reference documentation (#2106), the
    /// bindings of the coverage waves and CI's artifact.
    pub fn write_full_model(&self, directory: &Path) -> Result<usize, String> {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        for index in 0..self.workspace.crates.len() {
            let ident = &self.workspace.crates[index].info.ident;
            let path = directory.join(format!("{ident}.json"));
            std::fs::write(&path, self.crate_file(index).lines())
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Ok(self.workspace.crates.len())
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
        // Files of the model the tool no longer writes: the crate files of the committed model
        // of before, and the ID tables of crates without generated items.
        let kept: Vec<PathBuf> = self
            .files
            .iter()
            .map(|(relative, _)| root.join(relative))
            .collect();
        let kept_tables = ["types.txt", "properties.txt", "events.txt"];
        for (directory, extension) in [
            ("bindings/model/crates", "json"),
            ("bindings/model/ids", "txt"),
        ] {
            let Ok(entries) = std::fs::read_dir(root.join(directory)) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.extension().is_some_and(|found| found == extension)
                    && !kept.contains(&path)
                    && !kept_tables.contains(&name.as_str())
                {
                    changed.push(format!("{directory}/{name}"));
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
