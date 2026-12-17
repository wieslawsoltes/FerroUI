//! `cargo ferro coherence`: pure-Rust `cargo tree` feature-coherence verifier.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::Path;
use std::process::Command;

use crate::workspace::WorkspaceInfo;

/// Parsed `{package_spec -> {feature_csv}}` mapping from `cargo tree --prefix none -f "{p} || {f}"`.
pub type TreeFeatures = BTreeMap<String, BTreeSet<String>>;

pub fn run_coherence(ws: &WorkspaceInfo, args: &[String]) -> Result<u8, String> {
    let mut subgraph_root = "ferroui-base".to_string();
    let mut target: Option<String> = None;
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut check_wasm = false;
    let mut wasm_package = "control-catalog-browser".to_string();
    let mut locked = true;
    let mut allow_dual_root = false;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--subgraph-root" => {
                subgraph_root = iter.next().ok_or("--subgraph-root requires a crate name")?.clone();
            }
            "--target" => {
                target = Some(iter.next().ok_or("--target requires a target triple")?.clone());
            }
            "--group" => {
                let spec = iter.next().ok_or("--group requires NAME=PKG[,PKG...]")?;
                groups.push(parse_group_spec(spec)?);
            }
            "--check-wasm" => check_wasm = true,
            "--wasm-package" => {
                wasm_package = iter.next().ok_or("--wasm-package requires a package name")?.clone();
            }
            "--no-locked" => locked = false,
            "--allow-dual-root" => allow_dual_root = true,
            "-h" | "--help" => {
                println!(
                    "Usage: cargo ferro coherence [--subgraph-root CRATE] [--target TRIPLE] \\\n\
                     \x20      [--group NAME=PKG[,PKG...]]... [--check-wasm] [--wasm-package PKG] [--no-locked]\n\n\
                     Checks that shared crates in the core dependency subgraph resolve to coherent\n\
                     Cargo features across targets so switching targets does not invalidate builds."
                );
                return Ok(0);
            }
            other => return Err(format!("unknown option for `coherence`: {other}")),
        }
    }

    if groups.is_empty() {
        if ws.is_ferroui_repo {
            groups = vec![
                ("app".to_string(), vec!["ferroui-themes-winui".to_string()]),
                (
                    "app+dock".to_string(),
                    vec!["ferroui-themes-winui".to_string(), "ferrodock-runtime".to_string()],
                ),
                (
                    "headless".to_string(),
                    vec!["ferroui-themes-winui".to_string(), "ferroui-headless".to_string()],
                ),
                (
                    "desktop".to_string(),
                    vec!["ferroui-themes-winui".to_string(), "ferroui-desktop".to_string()],
                ),
            ];
        } else if ws.member_packages.len() >= 2 {
            groups = ws.member_packages.iter().map(|pkg| (pkg.clone(), vec![pkg.clone()])).collect();
        } else {
            return Err("provide at least two `--group NAME=PKG[,PKG...]` entries to compare".to_string());
        }
    }
    if groups.len() < 2 {
        return Err("at least two `--group` specifications are required".to_string());
    }

    let root = &ws.workspace_root;
    let normal_subgraph: BTreeSet<String> =
        cargo_tree(root, std::slice::from_ref(&subgraph_root), "normal,no-proc-macro", target.as_deref(), locked)?
            .into_keys()
            .collect();
    let full_subgraph: BTreeSet<String> =
        cargo_tree(root, std::slice::from_ref(&subgraph_root), "normal,build", target.as_deref(), locked)?
            .into_keys()
            .collect();

    let mut normal_trees = BTreeMap::new();
    let mut full_trees = BTreeMap::new();
    for (name, pkgs) in &groups {
        normal_trees.insert(
            name.clone(),
            cargo_tree(root, pkgs, "normal,no-proc-macro", target.as_deref(), locked)?,
        );
        full_trees.insert(name.clone(), cargo_tree(root, pkgs, "normal,build", target.as_deref(), locked)?);
    }

    let reference = &groups[0].0;
    let mut problems = Vec::new();
    problems.extend(check_target_normal_coherence(&normal_subgraph, &normal_trees));
    problems.extend(check_host_preservation(&full_subgraph, reference, &full_trees));
    if !allow_dual_root {
        problems.extend(check_single_root_unit(&subgraph_root, &full_trees));
    }

    if check_wasm {
        let wasm_tree = cargo_tree(
            root,
            std::slice::from_ref(&wasm_package),
            "normal,no-proc-macro",
            Some("wasm32-unknown-emscripten"),
            locked,
        )?;
        problems.extend(check_wasm_neutrality(&wasm_tree));
    }

    let target_label = target.as_deref().unwrap_or("host");
    let group_names: Vec<&str> = groups.iter().map(|(n, _)| n.as_str()).collect();
    if !problems.is_empty() {
        eprintln!(
            "feature coherence ({target_label}; {}): {} problem(s)",
            group_names.join(", "),
            problems.len()
        );
        for p in &problems {
            eprintln!("  - {p}");
        }
        return Ok(1);
    }

    println!(
        "feature coherence ({target_label}; {}): OK ({} target + {} full crates in {subgraph_root} subgraph)",
        group_names.join(", "),
        normal_subgraph.len(),
        full_subgraph.len()
    );
    Ok(0)
}

pub fn parse_group_spec(spec: &str) -> Result<(String, Vec<String>), String> {
    let (name, pkgs_csv) = spec
        .split_once('=')
        .ok_or_else(|| format!("group must be NAME=PKG[,PKG...], got {spec:?}"))?;
    let name = name.trim();
    let pkgs: Vec<String> = pkgs_csv
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if name.is_empty() || pkgs.is_empty() {
        return Err(format!("group must have non-empty name and packages, got {spec:?}"));
    }
    Ok((name.to_string(), pkgs))
}

pub fn parse_tree_features(output: &str) -> TreeFeatures {
    let mut map: TreeFeatures = BTreeMap::new();
    for raw_line in output.lines() {
        let line = strip_ansi_escapes(raw_line);
        let Some((raw_pkg, raw_feat)) = line.split_once(" || ") else {
            continue;
        };
        let pkg = clean_package_spec(raw_pkg);
        let feat = raw_feat.trim().strip_suffix(" (*)").unwrap_or(raw_feat.trim()).trim();
        if pkg.is_empty() {
            continue;
        }
        map.entry(pkg).or_default().insert(feat.to_string());
    }
    map
}

fn strip_ansi_escapes(input: &str) -> String {
    if !input.contains('\x1b') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn clean_package_spec(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    loop {
        let trimmed = s.trim_end();
        if let Some(before) = trimmed.strip_suffix(" (proc-macro)") {
            s = before.to_string();
            continue;
        }
        if let Some(open) = trimmed.rfind(" (") {
            let inside = &trimmed[open + 2..trimmed.len() - 1];
            if trimmed.ends_with(')')
                && (inside.starts_with('/')
                    || (inside.len() >= 2 && inside.as_bytes()[0].is_ascii_alphabetic() && inside.as_bytes()[1] == b':'))
            {
                s = trimmed[..open].to_string();
                continue;
            }
        }
        return trimmed.to_string();
    }
}

pub fn check_target_normal_coherence(
    subgraph: &BTreeSet<String>,
    trees: &BTreeMap<String, TreeFeatures>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for pkg in subgraph {
        let mut present: Vec<(&str, Vec<&str>)> = Vec::new();
        for (group, tree) in trees {
            if let Some(feats) = tree.get(pkg) {
                present.push((group.as_str(), feats.iter().map(String::as_str).collect()));
            }
        }
        if present.len() > 1 {
            let first = &present[0].1;
            if present.iter().any(|(_, v)| v != first) {
                let desc = present
                    .iter()
                    .map(|(g, v)| format!("{g}={v:?}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                problems.push(format!("target normal feature split on {pkg}: {desc}"));
            }
        }
    }
    problems
}

pub fn check_host_preservation(
    subgraph: &BTreeSet<String>,
    reference_group: &str,
    trees: &BTreeMap<String, TreeFeatures>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(ref_tree) = trees.get(reference_group) else {
        return problems;
    };
    for pkg in subgraph {
        let Some(ref_feats) = ref_tree.get(pkg) else {
            continue;
        };
        for (group, tree) in trees {
            if group == reference_group {
                continue;
            }
            let Some(other_feats) = tree.get(pkg) else {
                continue;
            };
            if ref_feats.iter().any(|f| !other_feats.contains(f)) {
                problems.push(format!(
                    "feature invalidation on {pkg} ({reference_group} -> {group}): {reference_group}={ref_feats:?}, {group}={other_feats:?}"
                ));
            }
        }
    }
    problems
}

pub fn check_single_root_unit(root_crate: &str, trees: &BTreeMap<String, TreeFeatures>) -> Vec<String> {
    let mut problems = Vec::new();
    for (group, tree) in trees {
        for (pkg, feats) in tree {
            if pkg.split_whitespace().next() == Some(root_crate) && feats.len() > 1 {
                problems.push(format!("duplicate feature sets for {pkg} within {group}: {feats:?}"));
            }
        }
    }
    problems
}

pub fn check_wasm_neutrality(wasm_tree: &TreeFeatures) -> Vec<String> {
    let mut problems = Vec::new();
    for (pkg, feat_sets) in wasm_tree {
        let name = pkg.split_whitespace().next().unwrap_or("");
        let forbidden: &[&str] = match name {
            "bitflags" => &["std"],
            "percent-encoding" => &["default"],
            _ => continue,
        };
        for csv in feat_sets {
            let tokens: BTreeSet<&str> = csv.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
            let leaked: Vec<&str> = forbidden.iter().copied().filter(|f| tokens.contains(f)).collect();
            if !leaked.is_empty() {
                problems.push(format!("WASM feature leak on {pkg}: unexpected feature(s) {leaked:?} in [{csv}]"));
            }
        }
    }
    problems
}

fn cargo_tree(
    workspace_root: &Path,
    packages: &[String],
    edges: &str,
    target: Option<&str>,
    locked: bool,
) -> Result<TreeFeatures, String> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut cmd = Command::new(&cargo);
    cmd.args(["tree", "--color=never"]);
    if locked {
        cmd.arg("--locked");
    }
    cmd.args(["-e", edges, "--prefix", "none", "-f", "{p} || {f}"]);
    if let Some(triple) = target {
        cmd.args(["--target", triple]);
    }
    for pkg in packages {
        cmd.args(["-p", pkg]);
    }
    let output = cmd
        .current_dir(workspace_root)
        .output()
        .map_err(|e| format!("failed to run `{cargo} tree`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{cargo} tree` failed: {}", stderr.trim()));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|e| format!("invalid UTF-8 from cargo tree: {e}"))?;
    Ok(parse_tree_features(&stdout))
}
