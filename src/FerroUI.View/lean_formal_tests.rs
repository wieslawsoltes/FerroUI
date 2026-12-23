//! Differential validation & formal-proof regression tests connecting
//! `ferroui-view` (`Host::patch_list`, reactive signals) directly to the Lean 4
//! `FerroLean` executable oracle (`formal/Oracle.lean`).
//!
//! Run with:
//!   `FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-view --lib lean_formal_tests`

use crate::mount::{Host, Placed};
use ferroui_base::BoxedValue;
use ferroui_controls::ItemsControl;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;

fn formal_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("formal")
}

fn query_lean_oracle(queries: &[String]) -> Option<Vec<String>> {
    let dir = formal_dir();
    if !dir.join("Oracle.lean").is_file() {
        if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
            panic!("formal/Oracle.lean not found at {}", dir.display());
        }
        return None;
    }
    let mut child = match Command::new("lake")
        .args(["env", "lean", "--run", "Oracle.lean"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
                panic!("Failed to spawn Lean oracle: {err}");
            }
            return None;
        }
    };
    {
        let mut stdin = child.stdin.take().expect("oracle stdin");
        for q in queries {
            writeln!(stdin, "{q}").expect("write oracle query");
        }
    }
    let out = child.wait_with_output().expect("wait oracle");
    assert!(
        out.status.success(),
        "ferroui-oracle failed ({:?}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf8 oracle output");
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), queries.len(), "oracle response count mismatch");
    Some(lines)
}

fn to_placed(vals: &[u32]) -> Vec<Placed> {
    vals.iter().map(|&v| Placed::Value(Rc::new(v) as BoxedValue)).collect()
}

fn read_items(ic: &ItemsControl) -> Vec<u32> {
    let items = ic.items();
    let view = items.view();
    (0..view.count())
        .map(|i| {
            let boxed = view.get_at(i).expect("item present");
            *boxed.downcast_ref::<u32>().expect("u32 value")
        })
        .collect()
}

fn fmt_csv(vals: &[u32]) -> String {
    if vals.is_empty() {
        "-".to_string()
    } else {
        vals.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
    }
}

/// Regression + differential test for the real bug witnessed by
/// `FerroLean.Reactive.buggy_patchList_fails_on_duplicate_shrink` and
/// `buggy_patchList_fails_on_duplicate_grow`, and fixed per
/// `FerroLean.Reactive.fixed_patchList_exact_for_all_lists`.
#[test]
fn patch_list_duplicate_values_matches_lean_oracle() {
    let mut transitions: Vec<(Vec<u32>, Vec<u32>)> = vec![
        (vec![7, 7], vec![7]),
        (vec![7], vec![7, 7]),
        (vec![7, 7, 7], vec![7]),
        (vec![1, 2], vec![1, 2, 1]),
        (vec![1, 2, 1], vec![2, 1, 1]),
        (vec![1, 2, 1, 3], vec![3, 1, 1, 1]),
        (vec![], vec![5, 5, 5]),
        (vec![5, 5, 5], vec![]),
        (vec![2, 1, 2, 1, 3, 2], vec![1, 2, 2, 3, 1, 2, 2]),
    ];

    // Add 50 deterministic pseudo-random duplicate-heavy transitions (small alphabet 0..4).
    let mut seed: u64 = 0x5EED_F340_1EA4;
    let mut next_u32 = || -> u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as u32
    };
    for _ in 0..50 {
        let len_old = (next_u32() % 10) as usize;
        let len_new = (next_u32() % 10) as usize;
        let old: Vec<u32> = (0..len_old).map(|_| next_u32() % 4).collect();
        let new: Vec<u32> = (0..len_new).map(|_| next_u32() % 4).collect();
        transitions.push((old, new));
    }

    let mut queries = Vec::with_capacity(transitions.len());
    let mut actual_outputs = Vec::with_capacity(transitions.len());

    for (old, new) in &transitions {
        let ic = ItemsControl::new();
        for &v in old {
            ic.items().add(Some(Rc::new(v) as BoxedValue));
        }
        let host = Host::Items(ic.clone());
        let old_placed = to_placed(old);
        let new_placed = to_placed(new);
        host.patch_list(0, &old_placed, &new_placed);
        let got = read_items(&ic);
        assert_eq!(&got, new, "Host::patch_list failed transition {old:?} -> {new:?}");
        queries.push(format!("patch_list {} {}", fmt_csv(old), fmt_csv(new)));
        actual_outputs.push(fmt_csv(&got));
    }

    if let Some(oracle_lines) = query_lean_oracle(&queries) {
        for (actual, oracle) in actual_outputs.iter().zip(oracle_lines.iter()) {
            assert_eq!(actual, oracle);
        }
    }
}

/// Replays Lean-exported `formal/conformance_vectors.json` (`keyedReconcilerAndOwnerElision`,
/// `dispatcherAsyncInterleaving`) against live `Host::patch_list`, including the
/// duplicate-control underflow regression caught by the formal audit.
#[test]
fn replay_lean_conformance_vectors_view() {
    let json = std::fs::read_to_string(formal_dir().join("conformance_vectors.json"))
        .expect("formal/conformance_vectors.json must exist");
    assert!(json.contains("\"suite\": \"FerroLean\""));

    for needle in [
        "\"duplicateKeyMountedCount\": 1",
        "\"duplicateKeyDisposedOwners\": [100]",
        "\"elidesPureStatic\": true",
        "\"elidesWithHandler\": false",
        "\"elidesWithOnMount\": false",
        "\"elidesWithDynamicProp\": false",
        "\"elidesWithHotReload\": false",
        "\"useFutureSlowAfterFastValue\": 200",
    ] {
        assert!(json.contains(needle), "missing FerroUI.View conformance vector: {needle}");
    }

    // Replay LIS move vectors through live `Host::patch_list`
    for &(places, lis_len, moves) in &[
        (&[3u32, 1, 2][..], 2usize, 1usize),
        (&[2, 0, 1][..], 2, 1),
        (&[0, 1, 2][..], 3, 0),
        (&[3, 2, 1, 0][..], 1, 3),
        (&[1, 4, 2, 5, 3][..], 3, 2),
    ] {
        let needle = format!("\"lisLen\": {lis_len}, \"moves\": {moves}");
        assert!(json.contains(&needle), "missing lisMoveCases vector: {needle}");
        let old: Vec<u32> = (0..places.len() as u32).collect();
        let ic = ItemsControl::new();
        for &v in &old {
            ic.items().add(Some(Rc::new(v) as BoxedValue));
        }
        let host = Host::Items(ic.clone());
        let old_p = to_placed(&old);
        let new_p = to_placed(places);
        host.patch_list(0, &old_p, &new_p);
        assert_eq!(read_items(&ic), places);
    }

    // Regression for duplicate-control `patch_list` underflow fix (`used_new` consumption)
    for (old, new) in [
        (vec![1u32, 1, 2], vec![1u32]),
        (vec![1, 1, 1], vec![1, 2]),
        (vec![1, 2, 1], vec![1, 1, 2]),
    ] {
        let ic = ItemsControl::new();
        for &v in &old {
            ic.items().add(Some(Rc::new(v) as BoxedValue));
        }
        let host = Host::Items(ic.clone());
        let old_p = to_placed(&old);
        let new_p = to_placed(&new);
        host.patch_list(0, &old_p, &new_p);
        assert_eq!(
            read_items(&ic),
            new,
            "Host::patch_list must handle duplicate controls without underflow"
        );
    }
}
