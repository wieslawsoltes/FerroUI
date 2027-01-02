//! Opt-in Lean 4 formal verification bindings for FerroUI beyond core primitives.
//!
//! Builds directly on ProGPU's and FerroUI's Lean 4.36.0 verification infrastructure
//! (`formal/FerroLean/Src/FerroUIVerified/` and `formal/FerroLean/Interconnected/VerifiedSpecsEndToEndBridge.lean`)
//! to provide:
//! 1. **Layout invariants** ([`layout`]): pairwise non-overlapping constraints and container
//!    containment for `StackPanel`, `DockPanel`, `Grid`, `WrapPanel`, and live FerroUI panels.
//! 2. **Measure/Arrange convergence** ([`convergence`]): fixed-point stability, acyclic
//!    single-pass convergence, well-founded descent, and `LAYOUT_MAX_PASSES = 10` termination.
//! 3. **Focus & keyboard routing** ([`focus`]): focus eligibility, strict modal focus containment,
//!    reversible `Cycle` / bounded `Contained` / `Once` / `None` tab stepping, IME protection,
//!    `Tunnel -> Bubble` handled short-circuiting, and ProGPU 6-bit modifier involution parity.
//! 4. **State-machine transitions** ([`state_machine`]): kernel-verified `CommonControl`,
//!    `FocusVisual`, `ModalDialog`, `AsyncView`, and `WizardFlow` machines, custom runtime
//!    verification, orthogonal `VisualStateGroup` isolation, and live `VisualStateManager` hooks.
//! 5. **Proof-generated Rust & XAML bindings** ([`verified_bindings`], [`xaml_bindings`]):
//!    typed Rust enums/tables and checked XAML `<VisualStateGroup>` / `VerifiedSpec.*` attached
//!    properties generated directly from Lean 4 proofs with zero-drift CI verification.

#![forbid(unsafe_code)]

pub mod convergence;
pub mod focus;
pub mod layout;
pub mod state_machine;
pub mod verified_bindings;
pub mod xaml_bindings;

#[cfg(test)]
mod lean_formal_tests;

pub use convergence::{
    composed_layout_extent, run_convergence, step_arrange_phase, step_full_pass, step_measure_phase,
    verify_layout_convergence, ConvergenceStatus, LayoutConvergenceReport, LayoutConvergenceSpec, LayoutPassState,
};
pub use focus::{
    handled_events_too_fires, remap_progpu_modifiers, route_key_event, tab_step_index, FocusNode, KeyRouteOutcome,
    KeyRoutingInput, KeyShortcutSpec, VerifiedFocusRouter, VerifiedNavMode,
};
pub use layout::{
    arrange_dock, arrange_grid, arrange_stack, arrange_wrap, check_contained_in, check_non_overlapping,
    check_non_overlapping_bool, grid_cell_rect, track_offset, verify_layoutables_non_overlapping,
    verify_panel_children_non_overlapping, DockSide, GridCellSpec, LayoutRect, LayoutViolation, NonOverlappingLayout,
    NonOverlappingWitness,
};
pub use state_machine::{
    attach_verified_visual_states, go_to_verified_state, visual_transition_score, CustomStateMachineSpec,
    CustomTransitionRule, OrthogonalGroupStateMap, StateMachineViolation, VerifiedCustomMachine,
};
pub use verified_bindings::{
    find_state_machine_desc, AsyncViewEvent, AsyncViewState, CommonControlEvent, CommonControlState,
    FocusVisualEvent, FocusVisualState, ModalDialogEvent, ModalDialogState, StateMachineDesc, TransitionDesc,
    VerifiedTheoremRef, WizardFlowEvent, WizardFlowState, ALL_VERIFIED_STATE_MACHINES, CERTIFIED_THEOREMS,
    GENERATED_LAYOUT_AND_FOCUS_XAML, GENERATED_STATE_MACHINES_XAML, LAYOUT_MAX_PASSES, LEAN_TOOLCHAIN,
    VALID_FOCUS_SPEC_IDS, VALID_LAYOUT_SPEC_IDS, VALID_STATE_MACHINE_SPEC_IDS, VERIFIED_SPEC_SCHEMA_VERSION,
    VERIFIED_XAML_NAMESPACE,
};
pub use xaml_bindings::{
    register_markup_types, VerifiedSpec, VerifiedXamlBinder, VerifiedXamlReport, XamlSpecViolation, ASSEMBLY,
};

#[cfg(feature = "xaml")]
pub use xaml_bindings::runtime_loader::{load_and_verify_xaml, VerifiedXamlLoadError};

/// Registers `FerroUI.Verified` XAML attached properties (`VerifiedSpec.*`) in FerroUI's type
/// and markup registries. Safe and idempotent to call multiple times.
pub fn register_types() {
    register_markup_types();
}
