//! Pure-Rust workspace synchronization with exact parity to `scripts/apps/sync-workspace.py`.
//!
//! Copies `[workspace.dependencies]`, `[profile.*]`, and `[patch.*]` from a FerroUI
//! checkout (typically `./FerroUI/Cargo.toml`) into an application's root `Cargo.toml`
//! between the exact managed markers, rebasing `path = "..."` entries relative to the
//! application workspace root.

use std::fs;
use std::path::Path;

pub const BEGIN_MARKER: &str = "# --- begin: synced from FerroUI/Cargo.toml (do not edit) ---";
pub const END_MARKER: &str = "# --- end: synced from FerroUI/Cargo.toml ---";

/// Result of synchronizing or checking a submodule app workspace manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncResult {
    pub in_sync: bool,
    pub updated: bool,
    pub rendered_block: String,
}

/// Render the synced workspace block from `ferroui_cargo_toml` text, rebasing relative
/// `path = "..."` values under `ferroui_rel_prefix` (e.g. `"FerroUI"`).
pub fn render_synced_block(ferroui_cargo_toml: &str, ferroui_rel_prefix: &str) -> String {
    let prefix = ferroui_rel_prefix.trim_end_matches('/');
    let mut kept = Vec::new();
    let mut keeping = false;

    for raw_line in ferroui_cargo_toml.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let header = &trimmed[1..trimmed.len() - 1];
            keeping = header == "workspace.dependencies"
                || header.starts_with("profile.")
                || header.starts_with("patch.");
        }
        if keeping {
            kept.push(rebase_path_assignments(raw_line, prefix));
        }
    }

    let body = kept.join("\n").trim().to_string();
    format!("{BEGIN_MARKER}\n{body}\n{END_MARKER}")
}

/// Replace or append the managed synced block inside `app_cargo_toml`.
pub fn apply_synced_block(app_cargo_toml: &str, rendered_block: &str) -> Result<String, String> {
    if let Some(start) = app_cargo_toml.find(BEGIN_MARKER) {
        let Some(end_rel) = app_cargo_toml[start..].find(END_MARKER) else {
            return Err("found BEGIN sync marker without matching END marker in Cargo.toml".into());
        };
        let end = start + end_rel + END_MARKER.len();
        let mut out = String::with_capacity(app_cargo_toml.len() + rendered_block.len());
        out.push_str(&app_cargo_toml[..start]);
        out.push_str(rendered_block);
        out.push_str(&app_cargo_toml[end..]);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        Ok(out)
    } else {
        let mut out = app_cargo_toml.trim_end().to_string();
        out.push_str("\n\n");
        out.push_str(rendered_block);
        out.push('\n');
        Ok(out)
    }
}

/// Synchronize (or check when `check_only == true`) `<app_root>/Cargo.toml` against `<ferroui_root>/Cargo.toml`.
pub fn sync_app_workspace(
    app_root: &Path,
    ferroui_root: &Path,
    check_only: bool,
) -> Result<SyncResult, String> {
    let ferroui_manifest_path = ferroui_root.join("Cargo.toml");
    let app_manifest_path = app_root.join("Cargo.toml");

    let ferroui_text = fs::read_to_string(&ferroui_manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", ferroui_manifest_path.display()))?;
    let app_text = fs::read_to_string(&app_manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", app_manifest_path.display()))?;

    let rel_prefix = ferroui_root
        .strip_prefix(app_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "FerroUI".to_string());

    let block = render_synced_block(&ferroui_text, &rel_prefix);
    let next_text = apply_synced_block(&app_text, &block)?;
    let in_sync = next_text == app_text;

    if !in_sync && !check_only {
        fs::write(&app_manifest_path, &next_text)
            .map_err(|e| format!("failed to write {}: {e}", app_manifest_path.display()))?;
    }

    Ok(SyncResult {
        in_sync,
        updated: !in_sync && !check_only,
        rendered_block: block,
    })
}

fn rebase_path_assignments(line: &str, prefix: &str) -> String {
    // Rebase `path = "src/..."` or `path = "external/..."` inside inline tables or key lines.
    if line.trim_start().starts_with('#') || !line.contains("path") {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len() + prefix.len() + 2);
    let mut rest = line;
    while let Some(idx) = rest.find("path") {
        out.push_str(&rest[..idx]);
        let after_kw = &rest[idx + 4..];
        let ws1 = after_kw.len() - after_kw.trim_start_matches([' ', '\t']).len();
        let after_ws1 = &after_kw[ws1..];
        let boundary_before = idx == 0
            || !rest.as_bytes()[idx - 1].is_ascii_alphanumeric()
                && rest.as_bytes()[idx - 1] != b'_'
                && rest.as_bytes()[idx - 1] != b'-';
        if boundary_before && after_ws1.starts_with('=') {
            let after_eq = &after_ws1[1..];
            let ws2 = after_eq.len() - after_eq.trim_start_matches([' ', '\t']).len();
            let after_ws2 = &after_eq[ws2..];
            if let Some(quoted) = after_ws2.strip_prefix('"') {
                if let Some(end_q) = quoted.find('"') {
                    let orig_path = &quoted[..end_q];
                    out.push_str("path");
                    out.push_str(&after_kw[..ws1]);
                    out.push('=');
                    out.push_str(&after_eq[..ws2]);
                    out.push('"');
                    if orig_path.starts_with('/') || orig_path.starts_with(&format!("{prefix}/")) {
                        out.push_str(orig_path);
                    } else {
                        out.push_str(prefix);
                        out.push('/');
                        out.push_str(orig_path);
                    }
                    out.push('"');
                    rest = &quoted[end_q + 1..];
                    continue;
                }
            }
        }
        out.push_str("path");
        rest = after_kw;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebases_workspace_deps_profiles_and_patches_idempotently() {
        let ferroui_toml = r#"[workspace]
members = ["src/FerroUI.Base"]

[workspace.dependencies]
ferroui-base = { version = "=0.7.0-preview.1", path = "src/FerroUI.Base" }
serde = "1.0"

[profile.dist]
lto = "fat"

[patch.crates-io]
foo = { path = "external/foo" }
"#;
        let block = render_synced_block(ferroui_toml, "FerroUI");
        assert!(block.contains("path = \"FerroUI/src/FerroUI.Base\""));
        assert!(block.contains("path = \"FerroUI/external/foo\""));
        assert!(block.contains("[profile.dist]"));
        assert!(!block.contains("members ="));

        let app_initial = "[workspace]\nmembers = [\"app\"]\nexclude = [\"FerroUI\"]\n";
        let synced = apply_synced_block(app_initial, &block).unwrap();
        assert!(synced.contains(BEGIN_MARKER));
        assert!(synced.contains(END_MARKER));
        let synced_again = apply_synced_block(&synced, &block).unwrap();
        assert_eq!(synced, synced_again);
    }
}
