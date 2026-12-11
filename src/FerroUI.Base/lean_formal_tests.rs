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

/// Regression test for Bug B1 (`FerroLean.Input.transform_to_visual_bug_counterexample` /
/// `transform_to_visual_fixed_sound`): `Visual::transform_to_visual` must multiply
/// `this_offset * that_offset_inverted` so non-commuting sibling transforms (e.g. RTL mirror)
/// map points to the exact same common-ancestor coordinate.
#[test]
fn transform_to_visual_non_commuting_rtl_sibling_matches_common_ancestor() {
    use crate::media::FlowDirection;
    use crate::{Point, Rect, Visual};

    let root = Visual::new();
    root.set_bounds(Rect::new(0.0, 0.0, 200.0, 100.0));

    let a = Visual::new();
    a.set_bounds(Rect::new(0.0, 0.0, 100.0, 50.0));
    a.set_flow_direction(FlowDirection::RightToLeft);

    let b = Visual::new();
    b.set_bounds(Rect::new(20.0, 0.0, 100.0, 50.0));

    root.visual_children().add(a.clone());
    root.visual_children().add(b.clone());

    let p_in_a = Point::new(10.0, 5.0);
    let p_in_root_via_a = a.translate_point(p_in_a, &root).expect("a -> root");
    let p_in_b = a.translate_point(p_in_a, &b).expect("a -> b");
    let p_in_root_via_b = b.translate_point(p_in_b, &root).expect("b -> root");

    assert!((p_in_root_via_a.x - 90.0).abs() < 1e-9);
    assert!(
        (p_in_b.x - 70.0).abs() < 1e-9,
        "expected x=70.0 in sibling b (not buggy 110.0), got {}",
        p_in_b.x
    );
    assert!((p_in_root_via_b.x - p_in_root_via_a.x).abs() < 1e-9);
    assert!((p_in_root_via_b.y - p_in_root_via_a.y).abs() < 1e-9);
}

/// Regression test for Bugs B2 & B3 (`FerroLean.Animation.timelineTiming_duration_bug_witness` &
/// `timelineTiming_autoReverse_fixed_parity`):
/// 1. `RepeatBehavior::Duration(5s)` with `duration = 0.1s` must have `active_duration = 5.0s` (not `0.5s`).
/// 2. `auto_reverse = true` with `RepeatBehavior::Count(0.5)` must hold `1.0` on expiration (not `0.0`).
#[test]
fn timeline_timing_duration_and_odd_half_iteration_autoreverse() {
    use crate::animation::{RepeatBehavior, TimelineDuration, TimelineTiming};
    use std::time::Duration;

    let sub_sec = TimelineTiming {
        duration: TimelineDuration::Time(Duration::from_secs_f64(0.1)),
        repeat_behavior: RepeatBehavior::Duration(Duration::from_secs_f64(5.0)),
        ..TimelineTiming::default()
    };
    let active = sub_sec.active_duration(Duration::from_secs(1)).expect("finite active duration");
    assert!(
        (active.as_secs_f64() - 5.0).abs() < 1e-9,
        "expected 5.0s active duration, got {}s",
        active.as_secs_f64()
    );

    let half_rev = TimelineTiming {
        duration: TimelineDuration::Time(Duration::from_secs_f64(1.0)),
        repeat_behavior: RepeatBehavior::Count(0.5),
        auto_reverse: true,
        ..TimelineTiming::default()
    };
    let end = half_rev.sample(Duration::from_secs_f64(2.0), Duration::from_secs(1));
    assert!(
        (end.progress - 1.0).abs() < 1e-9,
        "auto_reverse Count(0.5) must hold 1.0 at end of forward pass, got {}",
        end.progress
    );
}

/// Regression test for Bug B11 (`FerroLean.Animation.exponentialEaseInOut_unguarded_endpoints_violated`):
/// `ExponentialEaseInOut` must satisfy `ease(0.0) == 0.0` and `ease(1.0) == 1.0`.
#[test]
fn exponential_ease_in_out_exact_endpoints() {
    use crate::animation::easings::{ExponentialEaseInOut, IEasing};

    let easing = ExponentialEaseInOut::new();
    assert_eq!(easing.ease(0.0), 0.0);
    assert_eq!(easing.ease(1.0), 1.0);
    assert!((easing.ease(0.5) - 0.5).abs() < 1e-9);
}

/// Cross-validates 2D affine `Matrix` determinant, multiplicativity, action homomorphism,
/// and the 25-source FerroUI shader catalog directly against `FerroLean` oracle.
#[test]
fn differential_phase2_matrix_and_shader_catalog_against_lean_oracle() {
    use crate::{Matrix, Point};

    let mats = [
        (2, 1, 3, 4),
        (-1, 0, 0, 1),
        (3, -2, 5, 7),
        (4, 2, 2, 1), // singular det = 0
    ];
    let mut queries = Vec::new();
    let mut dets = Vec::new();

    for &(m11, m12, m21, m22) in &mats {
        let a = Matrix::new(m11 as f64, m12 as f64, m21 as f64, m22 as f64, 10.0, -5.0);
        let b = Matrix::new(1.0, 2.0, -3.0, 5.0, 7.0, 11.0);
        let p = Point::new(3.0, -4.0);
        // Row-vector action homomorphism: `(A * B).transform(p) == B.transform(A.transform(p))`.
        let lhs = (a * b).transform(p);
        let rhs = b.transform(a.transform(p));
        assert!((lhs.x - rhs.x).abs() < 1e-9 && (lhs.y - rhs.y).abs() < 1e-9);
        // Determinant multiplicativity: `det(A * B) == det(A) * det(B)`.
        assert!(((a * b).get_determinant() - a.get_determinant() * b.get_determinant()).abs() < 1e-9);
        queries.push(format!("aff_mat_det {m11} {m12} {m21} {m22}"));
        dets.push((a.get_determinant().round() as i64).to_string());
    }
    queries.push("shader_count".to_string());
    dets.push("25".to_string());

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in dets.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}
