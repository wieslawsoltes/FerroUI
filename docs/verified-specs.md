# Opt-In End-to-End Formal Verification Beyond Core Primitives

FerroUI builds on the Lean 4 (`v4.36.0`) formal verification work in **ProGPU** and **FerroLean** by providing **opt-in machine-checked specifications** beyond core rendering and property primitives:

1. **Layout Invariants** — 2D pairwise non-overlapping constraints, exact subpixel checks, ProGPU scissor/clip hit-test disjointness, and container containment for `StackPanel`, `DockPanel`, `Grid`, and `WrapPanel`, plus live FerroUI `Panel`/`Layoutable` verification.
2. **Measure/Arrange Convergence** — fixed-point stability across the full visual subtree, single-pass acyclic convergence, well-founded multi-pass descent, overflow-free monotonic `MinMax + Margin + DPI` composition, and hard termination within `LAYOUT_MAX_PASSES = 10` even under cyclic invalidations.
3. **Focus & Keyboard Routing** — focus eligibility (`Visual::is_attached_to_visual_tree`), strict modal focus-trap containment (`VerifiedModalFocusController`), `Cycle` / `Contained` / `Continue` / `Once` / `None` / `Local` tab stepping with exact forward/backward reversibility, IME composition preemption, `Tunnel -> Bubble` handled short-circuiting, exact shortcut modifier matching, and ProGPU 6-bit modifier involution parity bridged to live `KeyModifiers`.
4. **Verified UI State-Machine Transitions** — kernel-checked well-formedness (unique states, transition closure, determinism, 100% reachability, non-terminal deadlock freedom), unified [`VerifiedStateMachine`] trait + generic [`VerifiedMachineDriver`], orthogonal `VisualStateGroup` isolation, WinUI transition specificity scoring, five built-in FerroUI state machines (`CommonControl`, `FocusVisual`, `ModalDialog`, `AsyncView`, `WizardFlow`), and custom runtime-verified machines with checked XAML emission.
5. **Proof-Generated Rust & XAML Bindings** — checked Rust enums, trait impls, transition tables, theorem provenance metadata, and W3C XML 1.0 compliant XAML `<VisualStateGroup>` / `VerifiedSpec.*` templates in FerroUI's default XML namespace (`https://github.com/ferroui`), generated directly from Lean 4 proofs and verified for zero drift in CI.

## Opt-In Activation

Verification bindings are strictly opt-in so applications that do not enable them pay zero extra compile time or binary size:

```toml
# Via the FerroUI facade crate (default features do NOT enable verified specs):
[dependencies]
ferroui = { version = "=0.7.0-preview.1", features = ["verified"] }
# Or with live runtime XAML loading & visual-tree verification:
# ferroui = { version = "=0.7.0-preview.1", features = ["verified-xaml"] }

# Or directly against the standalone crate:
[dependencies]
ferroui-verified = { version = "=0.7.0-preview.1" }
# ferroui-verified = { version = "=0.7.0-preview.1", features = ["xaml"] }
```

The crate enforces `#![forbid(unsafe_code)]`.

## Architecture: Lean 4 Proofs -> Checked Rust & XAML -> Live Runtime

| Subsystem | Lean 4 Proof Module (`formal/FerroLean/`) | Key Theorems | Rust / XAML Binding |
|---|---|---|---|
| **Layout Invariants** | `Src/FerroUIVerified/LayoutInvariantsPart01.lean`, `LayoutInvariantsPart02.lean` | `check_non_overlapping_sound_complete`, `stack_arrange_pairwise_non_overlapping`, `stack_arrange_contained_in_bounds`, `dock_arrange_non_overlapping_and_contained`, `grid_disjoint_cells_non_overlapping`, `wrap_arrange_lines_non_overlapping` | `src/FerroUI.Verified/layout.rs` |
| **Measure/Arrange Convergence** | `Src/FerroUIVerified/LayoutConvergence.lean` | `measure_arrange_fixed_point_idempotent`, `acyclic_measure_arrange_converges_in_one_pass`, `well_founded_descent_converges_within_budget`, `cyclic_layout_terminates_within_max_passes`, `margin_minmax_dpi_composition_monotone_and_lower_bounded` | `src/FerroUI.Verified/convergence.rs` |
| **Focus & Keyboard Routing** | `Src/FerroUIVerified/FocusKeyboardRouting.lean` | `filtered_tab_candidates_always_eligible_and_modal_contained`, `cycle_mode_wraps_never_escapes_and_reversible`, `contained_none_once_mode_laws`, `ime_composition_blocks_shortcuts_and_navigation`, `handled_tunnel_suppresses_bubble_and_navigation`, `progpu_modifier_remap_involution` | `src/FerroUI.Verified/focus.rs` |
| **State Machines** | `Src/FerroUIVerified/StateMachineSpecsPart01.lean`, `StateMachineSpecsPart02.lean` | `step_spec_preserves_state_membership`, `run_trace_preserves_state_closure`, `orthogonal_group_update_preserves_other_groups`, `visual_transition_score_strict_hierarchy`, `all_verified_state_machines_well_formed` | `src/FerroUI.Verified/state_machine.rs` |
| **Proof-to-Rust / XAML Codegen** | `Src/FerroUIVerified/BindingCodegenPart01.lean`, `BindingCodegenPart02.lean` | `codegen_xaml_spec_ids_distinct_and_nonempty`, `codegen_xaml_transitions_closed_under_group_states`, `codegen_rust_constants_and_provenance_valid` | `src/FerroUI.Verified/verified_bindings.rs`, `src/FerroUI.Verified/xaml_bindings.rs`, `src/FerroUI.Verified/xaml/*.xaml` |
| **ProGPU <-> FerroUI Bridge** | `Interconnected/VerifiedSpecsEndToEndBridge.lean` | `verified_layout_to_compositor_aabb_non_overlap`, `verified_layout_to_progpu_scissor_clip_hit_disjoint`, `verified_layout_convergence_and_non_overlap_end_to_end`, `verified_modal_dialog_state_enforces_focus_trap`, `verified_state_machine_to_xaml_visual_state_soundness`, `progpu_modifier_remap_preserves_verified_shortcut_exactness` | `src/FerroUI.Verified/lean_formal_tests.rs` |

All proofs compile under `Lean 4.36.0` with `--wfail`, zero `sorry`, zero `native_decide`, zero custom axioms, and full `leanchecker --fresh FerroLean` independent kernel replay.

## Proof-Generated Rust & XAML Workflow

Checked Rust and XAML bindings are emitted directly from the compiled Lean 4 specification modules by `formal/ExportConformance.lean`:

```bash
# Regenerate proof-derived Rust bindings, XAML templates, and JSON conformance vectors
lake -d formal build --wfail export_conformance
lake -d formal exe export_conformance --write formal/conformance_vectors.json
lake -d formal exe export_conformance --verified-bindings .

# Verify full Lean proofs, independent kernel replay, zero-drift bindings, contracts & oracle
python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main

# Run live Rust <-> Lean 4 oracle differential, doc-tests & runtime XAML loader tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p ferroui-verified --features xaml --lib lean_formal_tests -- --nocapture
cargo test --locked --doc -p ferroui-verified --all-features
```

Generated artifacts checked for byte-exact zero drift by `formal/tools/verify.py`:
- `src/FerroUI.Verified/verified_bindings.rs` — `VerifiedStateMachine` trait, typed enums (`CommonControlState`/`Event`, `FocusVisualState`/`Event`, `ModalDialogState`/`Event`, `AsyncViewState`/`Event`, `WizardFlowState`/`Event`), transition tables, `CERTIFIED_THEOREMS`, and embedded XAML constants.
- `src/FerroUI.Verified/xaml/VerifiedStateMachines.xaml` — `<VisualStateManager.VisualStateGroups>` covering all five kernel-verified state machines.
- `src/FerroUI.Verified/xaml/VerifiedLayoutAndFocus.xaml` — modal layout + focus + state-machine template annotated with `VerifiedSpec.*` in the default FerroUI XML namespace.

## Usage Examples

### 1. Layout Non-Overlap & Subtree Measure/Arrange Convergence

```rust
use ferroui_base::layout::Layoutable;
use ferroui_base::{Ref, Size};
use ferroui_controls::{Panel, StackPanel};
use ferroui_verified::{
    verify_layout_convergence, verify_panel_children_non_overlapping, ConvergenceStatus,
    LayoutConvergenceSpec,
};

let panel = StackPanel::new();
// ... populate children ...
let lay: Ref<Layoutable> = panel.clone().upcast();
let report = verify_layout_convergence(&lay, Size::new(400.0, 300.0), LayoutConvergenceSpec::default());
assert_eq!(report.status, ConvergenceStatus::Converged);
assert!(report.fixed_point_verified);

let panel_ref: Ref<Panel> = panel.upcast();
let witness = verify_panel_children_non_overlapping(&panel_ref)?;
assert!(witness.rect_count() <= 1000);
```

### 2. Coupled Modal Dialog Focus Trap & IME-Safe Key Dispatch

```rust
use ferroui_base::input::KeyModifiers;
use ferroui_verified::{
    remap_ferro_key_modifiers, FocusNode, KeyRouteOutcome, KeyRoutingInput, ModalDialogEvent,
    ModalDialogState, VerifiedFocusRouter, VerifiedModalFocusController, VerifiedNavMode,
};

let router = VerifiedFocusRouter::new(vec![
    FocusNode {
        id: 1, tab_index: 0, tree_order: 0, focusable: true, is_tab_stop: true,
        enabled: true, visible: true, in_tree: true, scope_id: 1, modal_id: 10,
    },
    FocusNode {
        id: 2, tab_index: 1, tree_order: 1, focusable: true, is_tab_stop: true,
        enabled: true, visible: true, in_tree: true, scope_id: 1, modal_id: 10,
    },
]);
let mut controller = VerifiedModalFocusController::new(10, router);
controller.dispatch_dialog_event(ModalDialogEvent::BeginOpen);
assert_eq!(controller.dispatch_dialog_event(ModalDialogEvent::Opened), Some(ModalDialogState::Open));
assert_eq!(controller.active_modal(), Some(10));
assert_eq!(controller.step_tab(VerifiedNavMode::Continue, true), Some(2));
assert_eq!(controller.step_tab(VerifiedNavMode::Continue, true), Some(1)); // wraps inside modal 10

let outcome = controller.route_key(&[], KeyRoutingInput {
    is_composing: true,
    key_code: 9,
    modifier_mask: remap_ferro_key_modifiers(KeyModifiers::ALT) as u32,
    tunnel_handled: false,
    bubble_handled: false,
    is_nav_key: true,
});
assert_eq!(outcome, KeyRouteOutcome::ImeProcessed);
```

### 3. Proof-Generated State Machines & Checked End-to-End XAML Loading

```xml
<UserControl xmlns="https://github.com/ferroui"
             xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
             VerifiedSpec.StateMachine="ModalDialog">
  <DockPanel VerifiedSpec.LayoutInvariant="NonOverlappingDock"
             VerifiedSpec.MaxLayoutPasses="10"
             VerifiedSpec.FocusRouting="ModalContainedCycle"
             KeyboardNavigation.TabNavigation="Cycle">
    <!-- Proof-checked VisualStateGroup + non-overlapping children -->
  </DockPanel>
</UserControl>
```

```rust
use ferroui_base::Size;
use ferroui_verified::{
    load_and_verify_xaml_with_layout, ModalDialogEvent, ModalDialogState, VerifiedMachineDriver,
    GENERATED_LAYOUT_AND_FOCUS_XAML,
};

// With `features = ["xaml"]`: statically validates XAML, loads live controls via
// FerroRuntimeXamlLoader, runs bounded Measure/Arrange convergence, and enforces all
// attached VerifiedSpec.* layout, focus, and VisualStateManager invariants live.
let (control, static_report, live_report) =
    load_and_verify_xaml_with_layout(GENERATED_LAYOUT_AND_FOCUS_XAML, Size::new(400.0, 300.0))?;
assert_eq!(live_report.panels_verified, 3);

let mut driver = VerifiedMachineDriver::<ModalDialogState>::new();
assert_eq!(driver.step_visual_state(&control, ModalDialogEvent::BeginOpen, false), Some(ModalDialogState::Opening));
assert_eq!(driver.step_visual_state(&control, ModalDialogEvent::Opened, false), Some(ModalDialogState::Open));
```
