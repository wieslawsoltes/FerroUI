//! Differential validation & formal-proof regression tests connecting
//! `ferroui-base` directly to the Lean 4 `FerroLean` executable oracle (`formal/Oracle.lean`).
//!
//! Run with:
//!   `CARGO_TARGET_DIR=/Volumes/1TB-macOS/ferroui-target-val /Volumes/1TB-macOS/fcargo test -p ferroui-base --lib lean_formal_tests`

use crate::data::BindingPriority;
use crate::ferro_object_tests::Class1;
use crate::layout::{Layoutable, MinMax};
use crate::logical_tree::{ChildIndexChangedEventArgs, IChildIndexProvider};
use crate::property_store::{FramePriority, FrameType, ImmediateValueFrame, ValueFrame};
use crate::reactive::IDisposable;
use crate::styling::activators::{IStyleActivator, IStyleActivatorSink};
use crate::styling::{NthChildSelector, SelectorMatch, SelectorMatchResult};
use crate::{FerroObject, Ref, StyledElement};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::{Rc, Weak};

struct DummyDisposable;
impl IDisposable for DummyDisposable {
    fn dispose(&self) {}
}

struct DummyActivator;
impl IStyleActivator for DummyActivator {
    fn is_subscribed(&self) -> bool {
        false
    }
    fn get_is_active(&self) -> bool {
        true
    }
    fn subscribe(&self, _sink: Weak<dyn IStyleActivatorSink>) {}
    fn unsubscribe(&self, _sink: &Weak<dyn IStyleActivatorSink>) {}
    fn dispose(&self) {}
}

struct ConstChildProvider(Option<i32>);
impl IChildIndexProvider for ConstChildProvider {
    fn get_child_index(&self, _child: &StyledElement) -> i32 {
        -1
    }
    fn try_get_total_count(&self) -> Option<i32> {
        self.0
    }
    fn child_index_changed(&self, _handler: Rc<dyn Fn(&ChildIndexChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Rc::new(DummyDisposable)
    }
}

fn formal_dir() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/src/FerroUI.Base` -> repo root is `../..`
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("formal")
}

/// Runs a batch of queries against `lake env lean --run Oracle.lean`.
/// Returns `None` if `lake` is unavailable on a machine without Lean installed
/// (unless `FERROUI_REQUIRE_LEAN_ORACLE=1`, in which case it panics).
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

/// Regression test for the real bug discovered by `FerroLean.Properties.buggy_reevaluate_destroys_local_under_animation`
/// and fixed per `FerroLean.Properties.fixed_reevaluate_preserves_local_under_animation`:
/// removing an `Animation` `ValueFrame` via `ValueStore::remove_frame` (which runs
/// `reevaluate_effective_values`) MUST restore an underlying `LocalValue` instead of unsetting it.
#[test]
fn reevaluate_effective_values_preserves_local_under_removed_animation() {
    let obj = Class1::new();
    let prop = Class1::qux_property();
    obj.set_value(prop, 42);
    assert_eq!(obj.get_value(prop), 42);

    let anim_frame = ImmediateValueFrame::new(BindingPriority::Animation);
    anim_frame.add_value(prop.as_property(), 99i32);
    let frame_dyn: Rc<dyn ValueFrame> = anim_frame.clone();

    let owner: Ref<FerroObject> = obj.clone().upcast();
    owner.values().add_frame(&owner, frame_dyn.clone());
    assert_eq!(obj.get_value(prop), 99, "animation frame must override local value");

    // Removing the animation frame triggers `ValueStore::reevaluate_effective_values`.
    assert!(owner.values().remove_frame(&owner, &frame_dyn));
    assert_eq!(
        obj.get_value(prop),
        42,
        "removing an animation frame must restore the underlying LocalValue (42), not revert to default (5)"
    );

    // Cross-check directly with Lean 4 oracle when available.
    if let Some(res) = query_lean_oracle(&["reeval_fixed 42 99".to_string()]) {
        assert_eq!(res[0], "42 0 0");
    }
}

/// Exhaustively cross-validates `FramePriority::new` / `to_binding_priority` / `is_type`
/// against the formally verified `FerroLean.framePriority_roundtrip` oracle.
#[test]
fn differential_frame_priority_against_lean_oracle() {
    let priorities = [
        BindingPriority::Animation,
        BindingPriority::StyleTrigger,
        BindingPriority::Template,
        BindingPriority::Style,
    ];
    let frame_types = [FrameType::Style, FrameType::TemplatedParentTheme, FrameType::Theme];

    let mut queries = Vec::new();
    let mut rust_results = Vec::new();
    for p in priorities {
        for ft in frame_types {
            queries.push(format!("frame_priority {} {}", p as i32, ft as i32));
            let fp = FramePriority::new(p, ft);
            let decoded_p = fp.to_binding_priority();
            let decoded_t = if fp.is_type(FrameType::Style) {
                0
            } else if fp.is_type(FrameType::TemplatedParentTheme) {
                1
            } else {
                2
            };
            rust_results.push((p, ft, decoded_p, decoded_t));
        }
    }

    if let Some(oracle_lines) = query_lean_oracle(&queries) {
        for ((orig_p, orig_ft, dec_p, dec_t), line) in rust_results.iter().zip(oracle_lines.iter()) {
            let parts: Vec<i32> = line.split_whitespace().map(|s| s.parse().unwrap()).collect();
            assert_eq!(parts.len(), 3);
            assert_eq!(parts[1], *orig_p as i32);
            assert_eq!(parts[1], *dec_p as i32);
            assert_eq!(parts[2], *orig_ft as i32);
            assert_eq!(parts[2], *dec_t);
        }
    }
}

/// Cross-validates all 25 pairs of `SelectorMatch::and` and 120 `NthChildSelector::evaluate_index`
/// combinations (including `step = 0`, positive steps, negative steps) against Lean 4 oracle.
#[test]
fn differential_selector_lattice_and_nth_child_against_lean_oracle() {
    let variants = [
        (0, SelectorMatchResult::NeverThisType, SelectorMatch::NEVER_THIS_TYPE),
        (1, SelectorMatchResult::NeverThisInstance, SelectorMatch::NEVER_THIS_INSTANCE),
        (2, SelectorMatchResult::Sometimes, SelectorMatch::sometimes(Rc::new(DummyActivator))),
        (3, SelectorMatchResult::AlwaysThisInstance, SelectorMatch::ALWAYS_THIS_INSTANCE),
        (4, SelectorMatchResult::AlwaysThisType, SelectorMatch::ALWAYS_THIS_TYPE),
    ];

    let mut queries = Vec::new();
    let mut expected_ranks = Vec::new();
    for (r1, _, m1) in &variants {
        for (r2, _, m2) in &variants {
            queries.push(format!("selector_meet {r1} {r2}"));
            let combined = m1.clone().and(m2.clone());
            let rank = match combined.result() {
                SelectorMatchResult::NeverThisType => 0,
                SelectorMatchResult::NeverThisInstance => 1,
                SelectorMatchResult::Sometimes => 2,
                SelectorMatchResult::AlwaysThisInstance => 3,
                SelectorMatchResult::AlwaysThisType => 4,
            };
            expected_ranks.push(rank);
        }
    }

    let provider = ConstChildProvider(Some(10));
    let mut nth_expected = Vec::new();
    for idx0 in 0..8 {
        for step in [-3, -2, -1, 0, 1, 2, 3] {
            for offset in [0, 1, 2, 5] {
                let idx1 = idx0 + 1;
                queries.push(format!("nth_child {idx1} {step} {offset}"));
                let matched = NthChildSelector::evaluate_index(idx0, &provider, step, offset, false).result()
                    == SelectorMatchResult::AlwaysThisInstance;
                nth_expected.push(if matched { 1 } else { 0 });
            }
        }
    }

    if let Some(oracle_lines) = query_lean_oracle(&queries) {
        let mut cursor = 0;
        for rank in expected_ranks {
            assert_eq!(oracle_lines[cursor], rank.to_string());
            cursor += 1;
        }
        for matched in nth_expected {
            assert_eq!(oracle_lines[cursor], matched.to_string());
            cursor += 1;
        }
    }
}

/// Cross-validates `MinMax::new` on real `Layoutable` objects (including `NaN`, `INFINITY`,
/// `min > max`, and finite clamps) against `FerroLean.Layout.calcMinMax`.
#[test]
fn differential_min_max_against_lean_oracle() {
    let cases: &[(f64, f64, f64)] = &[
        (f64::NAN, 0.0, f64::INFINITY),
        (f64::NAN, 10.0, 50.0),
        (f64::NAN, 80.0, 50.0), // Min wins over Max!
        (30.0, 10.0, 50.0),
        (5.0, 10.0, f64::INFINITY),
        (120.0, 10.0, 50.0),
        (120.0, 80.0, 50.0),
        (0.0, 0.0, 0.0),
    ];

    let fmt_val = |v: f64| -> String {
        if v.is_nan() {
            "nan".to_string()
        } else if v.is_infinite() {
            "inf".to_string()
        } else {
            format!("{}", v as i64)
        }
    };

    let mut queries = Vec::new();
    let mut rust_pairs = Vec::new();
    for &(w, mn, mx) in cases {
        let lay = Layoutable::new();
        lay.set_width(w);
        lay.set_min_width(mn);
        lay.set_max_width(mx);
        let mm = MinMax::new(&lay);
        assert!(mm.min_width >= 0.0 && mm.min_width <= mm.max_width);
        queries.push(format!("min_max {} {} {}", fmt_val(w), fmt_val(mn), fmt_val(mx)));
        rust_pairs.push((fmt_val(mm.min_width), fmt_val(mm.max_width)));
    }

    if let Some(oracle_lines) = query_lean_oracle(&queries) {
        for ((lo, hi), line) in rust_pairs.iter().zip(oracle_lines.iter()) {
            assert_eq!(line, &format!("{lo} {hi}"));
        }
    }
}
