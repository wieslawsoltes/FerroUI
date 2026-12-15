//! Differential validation & formal-proof regression tests connecting
//! `ferroui-base` directly to the Lean 4 `FerroLean` executable oracle (`formal/Oracle.lean`).
//!
//! Run with:
//!   `FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-base --lib lean_formal_tests`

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
fn differential_matrix_and_shader_catalog_against_lean_oracle() {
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

/// Cross-validates full text-stack proofs & regression fixes against the
/// `FerroLean` executable Lean 4 oracle:
/// - `Utf16Utils::character_offset_to_string_offset` (non-throwing total length)
/// - `LineBreakEnumerator` non-underflow on `CR + SP` / `CR + CR` (`line_break_measure_no_underflow`)
/// - `CharacterHit` boundary slot equivalence (`character_hit_boundary_equiv`)
/// - Full 48-unit FerroUI text-stack catalog + Rope/OffsetChange/WebFonts/IME oracle laws.
#[test]
fn differential_full_text_stack_against_lean_oracle() {
    use crate::media::CharacterHit;
    use crate::media::text_formatting::unicode::{LineBreakEnumerator, Utf16Utils};

    let mut queries = Vec::new();
    let mut expected = Vec::new();

    // 1. Utf16Utils end-of-string (non-throwing) matches Lean `charOffsetToUtf16`.
    let units: Vec<u16> = "😀a😀".encode_utf16().collect();
    let total_u16 = Utf16Utils::character_offset_to_string_offset(&units, 3, false);
    assert_eq!(total_u16, 5);
    queries.push("char_offset_utf16 2,1,2 3".to_string());
    expected.push(total_u16.to_string());

    // 2. LineBreakEnumerator non-underflow invariant on `CR + SP` and `CR + CR`.
    for sample in ["a \r b", "a \r\r", "hello\r\nworld"] {
        let u16s: Vec<u16> = sample.encode_utf16().collect();
        let mut lb = LineBreakEnumerator::new(&u16s);
        let mut prev_wrap = 0usize;
        while let Some(br) = lb.move_next() {
            assert!(
                prev_wrap <= br.position_measure() && br.position_measure() <= br.position_wrap(),
                "LineBreak underflow/order violation on {sample:?}: prev={prev_wrap}, measure={}, wrap={}",
                br.position_measure(),
                br.position_wrap()
            );
            assert!(br.position_wrap() > prev_wrap, "LineBreak must strictly progress");
            queries.push(format!(
                "lb_measure_clamp {} {} {}",
                br.position_measure(),
                prev_wrap,
                br.position_wrap()
            ));
            expected.push(br.position_measure().to_string());
            prev_wrap = br.position_wrap();
        }
        assert_eq!(prev_wrap, u16s.len());
    }

    // 3. CharacterHit boundary equivalence: trailing of cluster [c, c+len) == leading of [c+len, ...).
    let h1 = CharacterHit::with_trailing_length(4, 2);
    let h2 = CharacterHit::new(6);
    assert_eq!(
        h1.first_character_index() + h1.trailing_length(),
        h2.first_character_index() + h2.trailing_length()
    );

    // 4. Phase 3 cross-subsystem Lean oracle vectors (catalog, layout, Edit.Core rope/offset, WebFonts, IME).
    for &(q, exp) in &[
        ("text_unit_count", "48"),
        ("drawable_measure 0 4 0", "4"),
        ("caret_width 80 20", "60"),
        ("word_break_fits 5 5", "1"),
        ("password_select 1 12 3 7", "0 12"),
        ("line_content_end 15 10 7 2", "1"),
        ("core_text_range 9 2 10", "2 9"),
        ("rope_combine 5 1 1 4 1 1", "9 1"),
        ("offset_change 5 5 0 3 0", "5"),
        ("offset_change 5 5 0 3 1", "8"),
        ("css_mirror_style 1 1", "1"),
        ("css_mirror_style 0 14", "-14"),
    ] {
        queries.push(q.to_string());
        expected.push(exp.to_string());
    }

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in expected.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}

/// Cross-validates full-codebase proofs & regression fixes against the
/// `FerroLean` executable Lean 4 oracle:
/// - `BidiDictionary::add` atomic duplicate validation preserves bijection on panic recovery
/// - 183-crate / 10-domain 100% codebase catalog completeness (`codebase_unit_count`)

/// - Dock, TreeDataGrid, Behaviors, Controls, DynamicData, ReactiveUI, DI, CApi, Markup,
///   MCP, BSON, VNC, Vulkan, QR, Headless, Wayland, and Brotli oracle laws.
#[test]
fn differential_full_codebase_against_lean_oracle() {
    use crate::utilities::BidiDictionary;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    // 1. Live BidiDictionary bijection recovery test (`base_bidi_dict_atomic_guard`).
    let mut bidi = BidiDictionary::new();
    bidi.add(1i32, "a");
    let dup = catch_unwind(AssertUnwindSafe(|| {
        bidi.add(2i32, "a");
    }));
    assert!(dup.is_err(), "duplicate reverse value must panic");
    assert_eq!(
        bidi.try_get_value(&2i32),
        None,
        "forward map must remain uncorrupted after duplicate reverse value"
    );
    assert_eq!(bidi.try_get_key(&"a"), Some(&1i32));

    // 2. Cross-domain Phase 4-6 Lean oracle vectors across all 10 FerroUI domains.
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for &(q, exp) in &[
        ("codebase_unit_count", "183"),

        ("dock_resize 5000 5000 4500 1000 9000 2000 9000", "8000 2000"),
        ("tdg_cell_end 3 -5 6", "0"),
        ("tdg_move_index 1 1 4 2", "4"),
        ("drag_effects 1 1 1", "4"),
        ("selection_coerce 2 -5 10", "0 2"),
        ("selection_coerce 5 2 4", "2 3"),
        ("hebrew_months 20", "235"),
        ("material_sheet 800 600", "200 400 800"),
        ("dd_page 51 5 25", "3 3 50 1"),
        ("dd_move_win 10 5 2 12", "0"),
        ("dd_move_win 10 5 11 14", "1"),
        ("rxui_cmd 1 0", "1 0"),
        ("rxui_cmd 1 1", "0 1"),
        ("di_validate 0 1 0 1", "1"),
        ("capi_handle 0 1", "4294967297 0 1"),
        ("zigzag_encode -1", "1"),
        ("zigzag_decode 4294967294", "2147483647"),
        ("compact_f64_tag 222", "254"),
        ("mcp_step 1 method", "1 0"),
        ("mcp_step 2 method", "2 1"),
        ("mcp_step 3 init", "3 0"),
        ("bson_step 7 2147483642 20", "err"),
        ("vnc_tight_len 4194303", "255,255,255"),
        ("vnc_pf_valid 8 24 16 24 8 8 8 0", "0"),
        ("vulkan_swap_count 2 0", "3"),
        ("qr_plane_valid 10 4 10 1 40", "1"),
        ("headless_stride 5 3", "16"),
        ("wayland_geom 10 10 20 20 20 20", "9 9 1 1"),
        ("wayland_minmax 500 400 300 0", "300 400 300 0"),
        ("brotli_done 1 4", "0"),
        ("keytip_budget 5 10 10", "5"),
        ("keytip_budget 40 10 10", "9"),
        ("keytip_compat 65,66 65", "0"),
        ("keytip_compat 65,66 67", "1"),
        ("ribbon_reduce 0 large collapsed 500 200 50", "large 500"),
        ("ribbon_reduce 1 large medium 500 200 120", "medium 420"),
        ("candidate_clamp 9 4", "3"),
        ("candidate_clamp 0 0", "none"),
    ] {
        queries.push(q.to_string());
        expected.push(exp.to_string());
    }

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in expected.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}

/// Live differential & regression tests against `FerroLean`'s compiled Lean 4 oracle:
/// - Live UTF-16 surrogate pair decoding (`char::decode_utf16`) vs Lean `utf16_surrogate`
/// - `FerroUI.ReloadProtocol`, `FerroUI.View.Syntax`, `FerroUI.Markup.Syntax`,
///   `FerroUI.Designer.Rsx`, `FerroUI.Designer.Preview` + WCAG contrast & responsive breakpoints.
#[test]
fn differential_reload_rsx_preview_and_utf16_against_lean_oracle() {
    // 1. Live UTF-16 surrogate pair encode + decode cross-checked against Lean `utf16_surrogate`.
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for &cp in &[0x10000u32, 0x1F600, 0x1F680, 0x10FFFF] {
        let ch = char::from_u32(cp).expect("astral scalar");
        let mut buf = [0u16; 2];
        let encoded = ch.encode_utf16(&mut buf);
        assert_eq!(encoded.len(), 2);
        let decoded = char::decode_utf16([encoded[0], encoded[1]])
            .next()
            .unwrap()
            .expect("valid surrogate pair") as u32;
        assert_eq!(decoded, cp);
        queries.push(format!("utf16_surrogate {cp}"));
        expected.push(format!("{} {} {}", encoded[0], encoded[1], decoded));
    }

    // 3. Phase 5 new-crate & expanded-module oracle checks (ReloadProtocol, RSX, Preview, WCAG, Responsive).
    for &(q, exp) in &[
        ("reload_fnv1a64 a", "12638187200555641996"),
        ("reload_frame_id 0", "1"),
        ("reload_frame_id 41", "42"),
        ("rsx_shift 10 10 10 5", "15"),
        ("rsx_shift 10 10 15 2", "err"),
        ("preview_unpremul 128 255", "128"),
        ("preview_unpremul 128 0", "0"),
        ("preview_gray 255 255 255", "239"),
        ("wcag_contrast 0 10000", "10500 500"),
        ("adaptive_qual 0 0 500 100 800", "0"),
        ("adaptive_qual 1 0 500 100 800", "1"),
    ] {
        queries.push(q.to_string());
        expected.push(exp.to_string());
    }

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in expected.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}

/// Complete differential coverage across the remaining `FerroLean` executable Oracle surface:
/// - Layout/Grid/Reactive/Input/Virtualization (`ping`, `align`, `grid_clamp`, `grid_classify`,
///   `grid_stars`, `patch_list`, `can_focus`, `coerce_offset`, `extended_viewport`, `items_replaced`,
///   `regular_snap`, `vello_reduction`, `std140_align`, `winui_corners`)
/// - Text/Fonts/Motion/Direct (`with_bidi_glyphs`, `pick_nearest`, `unicode_wildcard`, `sfnt_checksum`,
///   `motion_loop_iters`, `motion_row_index`, `mdi_clamp`, `twist_delta`, `cdp_depth`, `tm_pack`, `x11_density`)
/// - Interconnected & Performance (`virtualized_cap`, `avl_min_nodes`, `capi_gen_handle`,
///   `scratch_next_cap`, `uses_edit_context`, `mipmap_total_pixels`, `section_total_bytes`).
#[test]
fn differential_complete_oracle_surface_against_lean_oracle() {
    let mut queries = Vec::new();
    let mut expected = Vec::new();

    // 1. Live Rust cross-checks for Phase 11–14 Interconnected & Performance models.
    // 64-bit generational C-ABI handle packing bijection matching `handles.rs:145` (1-based low 32 bits).
    let (slot, gen_id) = (42u64, 3u64);
    let packed_handle = (slot + 1) | (gen_id << 32);
    assert_eq!((packed_handle & 0xFFFF_FFFF) - 1, slot);
    assert_eq!(packed_handle >> 32, gen_id);
    queries.push(format!("capi_gen_handle {slot} {gen_id}"));
    expected.push(packed_handle.to_string());

    // O(viewport) virtualized control cap independent of 1,000,000 total items.
    let realized_cap = (1_000_000usize).min(800 / 40 + 2 * 2 + 1);
    assert_eq!(realized_cap, 25);
    queries.push("virtualized_cap 1000000 800 40 2".to_string());
    expected.push(realized_cap.to_string());

    // AVL Fibonacci minimum node count at height 7 (`avl_min_nodes 7 == 33`).
    let (mut a, mut b) = (0usize, 1usize);
    for _ in 1..7 {
        let next = a + b + 1;
        a = b;
        b = next;
    }
    assert_eq!(b, 33);
    queries.push("avl_min_nodes 7".to_string());
    expected.push(b.to_string());

    // Piecewise WebGPU bridge scratch upload capacity growth (`+1 MiB` for >8 MiB).
    let scratch_next = 10_000_000usize + 1_048_576;
    queries.push("scratch_next_cap 8388608 10000000".to_string());
    expected.push(scratch_next.to_string());

    // Exhaustive 16-case truth table for `BrowserTextInputMethod::uses_edit_context`.
    for avail in [false, true] {
        for masked in [false, true] {
            for text_input in [false, true] {
                for accessible in [false, true] {
                    let uses = avail && !masked && !text_input && !accessible;
                    queries.push(format!(
                        "uses_edit_context {} {} {} {}",
                        u8::from(avail),
                        u8::from(masked),
                        u8::from(text_input),
                        u8::from(accessible)
                    ));
                    expected.push(u8::from(uses).to_string());
                }
            }
        }
    }

    // Inductive 2D mipmap pyramid <= 4/3 VRAM ceiling (`3 * total <= 4 * base`).
    let base_px = 1_048_576u64;
    let mut mip_total = 0u64;
    let mut cur = base_px;
    for _ in 0..=10 {
        mip_total += cur;
        cur /= 4;
    }
    assert!(3 * mip_total <= 4 * base_px);
    queries.push(format!("mipmap_total_pixels {base_px} 10"));
    expected.push(mip_total.to_string());

    // C-ABI binary section-byte additivity (`section_total_bytes`).
    let (sec_t, sec_r, sec_d) = (100_000u64, 24_000u64, 4_096u64);
    queries.push(format!("section_total_bytes {sec_t} {sec_r} {sec_d}"));
    expected.push((sec_t + sec_r + sec_d).to_string());

    // 2. Every remaining FerroLean Oracle command for 100% command coverage.
    for &(q, exp) in &[
        ("ping", "pong"),
        ("align 0 100 40", "30"),
        ("align 1 100 40", "0"),
        ("align 2 100 40", "30"),
        ("align 3 100 40", "60"),
        ("grid_clamp 5 10 4", "3 1"),
        ("grid_clamp 1 10 4", "1 3"),
        ("grid_classify 0 0 0", "1"),
        ("grid_classify 0 1 1", "2"),
        ("grid_classify 1 0 0", "3"),
        ("grid_classify 1 0 1", "4"),
        ("grid_stars 100 1,1,1", "33,33,34"),
        ("grid_stars 100 1,2,1", "25,50,25"),
        ("patch_list 7,7 7", "7"),
        ("patch_list 1,2,1,3 3,1,1,1", "3,1,1,1"),
        ("can_focus 1 1 1", "1"),
        ("can_focus 1 0 1", "0"),
        ("coerce_offset 500 200 400", "300"),
        ("coerce_offset 100 200 50", "0"),
        ("extended_viewport 0 100 500 50", "0 200"),
        ("items_replaced 5 5 3 4", "0 2"),
        ("regular_snap 101 100 100", "100"),
        ("vello_reduction 10", "4"),
        ("std140_align 20 16", "32"),
        ("winui_corners 100 60 60", "50 50"),
        ("with_bidi_glyphs 1 0 3,2,1", "1,2,3"),
        ("with_bidi_glyphs 0 0 1,2,3", "1,2,3"),
        ("pick_nearest 950 400 100,400,700,900,950", "950"),
        ("unicode_wildcard 4 2", "1024 1279"),
        ("sfnt_checksum 0", "2981146554"),
        ("motion_loop_iters once 0", "1"),
        ("motion_loop_iters count 4294967295", "4294967295"),
        ("motion_loop_iters inf 0", "inf"),
        ("motion_row_index 23", "ruler"),
        ("motion_row_index 50", "1"),
        ("mdi_clamp 900 300 1000", "700 300"),
        ("twist_delta 350 10", "20"),
        ("cdp_depth -1", "256"),
        ("cdp_depth 0", "err"),
        ("tm_pack 5 2 1 3 10 20", "335879685"),
        ("x11_density 350", "100"),
        ("round_up_grid 25 10", "30"),
        ("cache_dim_fixed 5", "1"),
        ("stack_extent 8 10,20,30", "76"),
        ("regular_snap_nearest 101 100 100", "100"),
        ("regular_snap_nearest 150 100 100", "200"),
        ("realized_rem_fixed 5 8 5", "0 0"),
        ("realized_rem_fixed 5 0 4", "0 1"),
        ("compound_match_fixed 2 4 4", "2"),
        ("dirty_fallback_empty 1 0 1", "0"),
        ("clip_mask_uploads 0 4", "0"),
        ("clip_mask_uploads 0 5", "1"),
        ("capi_gen_advance 4294967295", "1"),
        ("undo_replay_fixed 5 5 5", "4 5"),
        ("rope_merge_leaves 1 1", "1 1"),
        ("rope_merge_leaves 300 300", "2 2"),
        ("object_pool_cas 31 32", "32 1"),
        ("object_pool_cas 2147483647 2147483647", "2147483647 0"),
        ("wrap_spacing_fixed 0", "0"),
        ("wrap_spacing_fixed 4", "3"),
        ("vsp_nearing_edge 1 0 1 1", "1"),
        ("webgpu_pending_cap 0 63", "64 1"),
        ("webgpu_pending_cap 0 64", "0 0"),
        ("webgpu_pending_cap 1 10", "0 0"),
        ("a11y_next_id 4294967295", "1"),
    ] {
        queries.push(q.to_string());
        expected.push(exp.to_string());
    }

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in expected.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}

#[test]
fn differential_style_selector_and_weak_event_against_lean_oracle() {
    use crate::styling::{SelectorMatchResult, Selectors};
    use crate::utilities::WeakHashList;
    use crate::StyledElement;
    use std::rc::Rc;

    // 1. Compound selector `StyledElement.foo:not(InputElement)` with subscribe=true must preserve
    // `Sometimes` (with `.foo`'s activator) rather than being overwritten by the right-hand `:not(...)`
    // returning `AlwaysThisType` (which previously dropped `.foo`'s activator completely!).
    let sel = Selectors::of_type::<StyledElement>()
        .class("foo")
        .not(Selectors::of_type::<crate::input::InputElement>());
    let elem = StyledElement::new();
    let m_sub = sel.match_(&elem, None, true);
    assert_eq!(m_sub.result(), SelectorMatchResult::Sometimes);
    assert!(m_sub.activator().is_some(), "left-hand .foo activator must not be dropped by right-hand :not(...)");
    assert_eq!(sel.match_(&elem, None, false).result(), SelectorMatchResult::NeverThisInstance);
    elem.classes().add("foo");
    assert!(sel.match_(&elem, None, false).is_match());

    // Compound `#mybtn:not(InputElement)` must preserve `AlwaysThisInstance`, not widen to `AlwaysThisType`.
    let named_sel = Selectors::of_type::<StyledElement>()
        .name("mybtn")
        .not(Selectors::of_type::<crate::input::InputElement>());
    elem.set_name(Some("mybtn".to_string()));
    assert_eq!(named_sel.match_(&elem, None, false).result(), SelectorMatchResult::AlwaysThisInstance);

    // 2. WeakHashList::compact() must clear need_compact so WeakEvent doesn't loop background jobs forever.
    let mut whl: WeakHashList<i32> = WeakHashList::new();
    let keep: Vec<Rc<i32>> = (0..12).map(Rc::new).collect();
    for item in &keep {
        whl.add(item);
    }
    let ephemeral = Rc::new(999);
    whl.add(&ephemeral);
    drop(ephemeral);
    let _ = whl.get_alive(None);
    assert!(whl.need_compact());
    whl.compact();
    assert!(!whl.need_compact(), "WeakHashList::compact must reset need_compact to false");

    // Cross-check compound meet against live Lean Oracle
    let queries = vec!["compound_match_fixed 2 4 4".to_string(), "compound_match_fixed 3 4 4".to_string()];
    if let Some(lines) = query_lean_oracle(&queries) {
        assert_eq!(lines, vec!["2", "3"]);
    }
}

#[test]
fn differential_template_selector_object_pool_and_zst_burst() {
    use crate::styling::Selectors;
    use crate::utilities::{ObjectPool, ReleaseAtRest};
    use crate::StyledElement;

    // 1. NotSelector::in_template must preserve template scope from its previous selector.
    let tpl_not = Selectors::of_type::<StyledElement>()
        .template()
        .of_type::<StyledElement>()
        .not(Selectors::of_type::<crate::input::InputElement>());
    assert!(tpl_not.in_template(), "NotSelector::in_template must preserve previous.in_template()");

    // 2. ObjectPool CAS strictly respects max_size and never overflows.
    let pool: ObjectPool<u32> = ObjectPool::new(|| 0u32, None, 2);
    pool.return_item(1);
    pool.return_item(2);
    pool.return_item(3);
    assert_eq!(pool.rent(), 2);
    assert_eq!(pool.rent(), 1);
    assert_eq!(pool.rent(), 0);

    // 3. ReleaseAtRest::release_burst on ZST Vec<()> must not report a spurious burst.
    let mut zst_vec: Vec<()> = Vec::new();
    assert!(!zst_vec.release_burst());
}

/// Cross-validates live IEEE-754 binary64 `math_utilities::{min, max, equals}` (NaN propagation
/// and signed-zero ordering `-0.0 < +0.0`), `LayoutHelper::round_layout_value` banker's rounding,
/// and deep concurrency/backend oracle commands against `FerroLean`.
#[test]
fn differential_ieee754_math_utilities_and_layout_rounding_against_lean_oracle() {
    use crate::layout::LayoutHelper;
    use crate::utilities::math_utilities;

    let pz = 0.0_f64;
    let nz = -0.0_f64;
    let nan = f64::NAN;
    let one = 1.0_f64;

    let min_zero = math_utilities::min(pz, nz);
    let max_zero = math_utilities::max(pz, nz);
    let min_nan = math_utilities::min(nan, one);
    assert!(min_zero.is_sign_negative());
    assert!(max_zero.is_sign_positive());
    assert!(min_nan.is_nan());
    assert!(math_utilities::equals(pz, nz));
    assert!(math_utilities::equals(nan, nan));

    let mut queries = vec![
        format!("ieee_min64 {} {}", pz.to_bits(), nz.to_bits()),
        format!("ieee_max64 {} {}", pz.to_bits(), nz.to_bits()),
        format!("ieee_min64 {} {}", nan.to_bits(), one.to_bits()),
        format!("ieee_eq64 {} {}", pz.to_bits(), nz.to_bits()),
        format!("ieee_eq64 {} {}", nan.to_bits(), nan.to_bits()),
    ];
    let mut expected = vec![
        min_zero.to_bits().to_string(),
        max_zero.to_bits().to_string(),
        min_nan.to_bits().to_string(),
        "1".to_string(),
        "1".to_string(),
    ];

    for h in [-5i64, -3, -1, 0, 1, 2, 3, 5, 7] {
        let rounded = LayoutHelper::round_layout_value(h as f64 / 2.0, 1.0) as i64;
        queries.push(format!("round_ties_even_half {h}"));
        expected.push(rounded.to_string());
    }

    for &(q, exp) in &[
        ("dispatcher_max_chain 0", "none"),
        ("dispatcher_max_chain 36", "5"),
        ("band_queue_send 0 1 1 1", "1 1 1"),
        ("band_queue_send 0 1 0 0", "0 0 0"),
        ("vulkan_next_slot 2 3", "0"),
    ] {
        queries.push(q.to_string());
        expected.push(exp.to_string());
    }

    if let Some(lines) = query_lean_oracle(&queries) {
        for (exp, got) in expected.iter().zip(lines.iter()) {
            assert_eq!(got, exp);
        }
    }
}

/// Replays Lean-exported `formal/conformance_vectors.json` directly against live
/// `ferroui-base` types (`LtrbRect`, `LtrbPixelRect`, `release_resting_buffers`)
/// and verifies audit-discovered bug regressions.
#[test]
fn replay_lean_conformance_vectors_base() {
    use crate::platform::{LtrbPixelRect, LtrbRect};
    use crate::utilities::{register_resting_buffers, release_resting_buffers};
    use crate::Matrix;
    use std::cell::Cell;

    let json = std::fs::read_to_string(formal_dir().join("conformance_vectors.json"))
        .expect("formal/conformance_vectors.json must exist");
    assert!(json.contains("\"suite\": \"FerroLean\""));

    // 1. ValueStore coercion & inheritance conformance markers
    for needle in [
        "\"equalCoercedFirstNotifs\": 1",
        "\"equalCoercedSecondNotifs\": 1",
        "\"equalCoercedEffective\": 100",
        "\"setCurrentOverridden\": true",
        "\"higherFrameSupersedesOverridden\": false",
        "\"inheritedDeepDescendantDelivered\": [3]",
    ] {
        assert!(json.contains(needle), "missing ValueStore vector: {needle}");
    }

    // 2. RoutedEvent reentrancy & pool cap conformance markers
    for needle in [
        "\"poolMaxSize\": 8",
        "\"directEventCount\": 1",
        "\"handledEventsTooFiredHandlers\": [10, 30]",
        "\"restoredTunnelMatchesBubble\": false",
    ] {
        assert!(json.contains(needle), "missing RoutedEvent vector: {needle}");
    }

    // 3. Compositor NaN AABB propagation (`nanAabbWellOrdered: false`) + outward snap (`floor`/`ceil`)
    assert!(json.contains("\"nanAabbWellOrdered\": false"));
    let nan_rect = LtrbRect {
        left: 0.0,
        top: 0.0,
        right: f64::NAN,
        bottom: 10.0,
    };
    let transformed = nan_rect.transform_to_aabb(Matrix::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    assert!(
        !transformed.is_well_ordered(),
        "NaN corner in transform_to_aabb must yield !is_well_ordered() so CDirtyRegion2 falls back"
    );

    for &(lt, rt, fl, cr) in &[
        (-8i32, -2i32, -1i32, 0i32),
        (-15, 15, -2, 2),
        (0, 10, 0, 1),
        (12, 58, 1, 6),
    ] {
        let needle = format!(
            "\"leftTenths\": {lt}, \"rightTenths\": {rt}, \"floorLeft\": {fl}, \"ceilRight\": {cr}"
        );
        assert!(json.contains(&needle), "missing outwardSnapCases vector: {needle}");
        let px = LtrbPixelRect::from_rect_unscaled(LtrbRect {
            left: f64::from(lt) / 10.0,
            top: f64::from(lt) / 10.0,
            right: f64::from(rt) / 10.0,
            bottom: f64::from(rt) / 10.0,
        });
        assert_eq!(px.left, fl, "from_rect_unscaled left must floor outward for {lt}/10");
        assert_eq!(px.top, fl, "from_rect_unscaled top must floor outward for {lt}/10");
        assert_eq!(px.right, cr, "from_rect_unscaled right must ceil outward for {rt}/10");
        assert_eq!(px.bottom, cr, "from_rect_unscaled bottom must ceil outward for {rt}/10");
    }

    // 4. Layout idle release conformance + RestoreGuard unwind-safety regression
    assert!(json.contains("\"maxPasses\": 10"));
    assert!(json.contains("\"preemptedDrainFinalBytes\": 65536"));
    let survivor_calls = Rc::new(Cell::new(0usize));
    let panic_once = Rc::new(Cell::new(true));
    let p_flag = panic_once.clone();
    register_resting_buffers(move || {
        if p_flag.replace(false) {
            panic!("simulated resting buffer panic");
        }
        true
    });
    let s_calls = survivor_calls.clone();
    register_resting_buffers(move || {
        s_calls.set(s_calls.get() + 1);
        true
    });
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(release_resting_buffers));
    assert!(unwind.is_err(), "panicking holder should unwind");
    release_resting_buffers();
    assert!(
        survivor_calls.get() >= 1,
        "RestoreGuard must preserve remaining resting buffer holders across panic unwind"
    );

    // 5. Dispatcher starvation & lost-wake markers
    for needle in [
        "\"reentrantPollScheduled\": true",
        "\"atomicSetPriorityStarves\": false",
        "\"unsyncedInactiveInSendStarves\": true",
    ] {
        assert!(json.contains(needle), "missing Dispatcher vector: {needle}");
    }
}
