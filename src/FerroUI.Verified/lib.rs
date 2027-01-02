//! Opt-in Lean 4 formal verification bindings for FerroUI beyond core primitives.
//!
//! Builds directly on ProGPU's and FerroUI's Lean 4.36.0 verification infrastructure
//! (`formal/FerroLean/Src/FerroUIVerified/` and `formal/FerroLean/Interconnected/VerifiedSpecsEndToEndBridge.lean`)
//! to provide:
//! 1. **Layout invariants** ([`layout`]): pairwise non-overlapping constraints, exact subpixel
//!    checks, ProGPU scissor/clip disjointness, and container containment for `StackPanel`,
//!    `DockPanel`, `Grid`, `WrapPanel`, and live FerroUI panels.
//! 2. **Measure/Arrange convergence** ([`convergence`]): fixed-point stability across the full
//!    visual subtree, acyclic single-pass convergence, well-founded descent, and
//!    `LAYOUT_MAX_PASSES = 10` termination.
//! 3. **Focus & keyboard routing** ([`focus`]): focus eligibility, strict modal focus containment,
//!    [`VerifiedModalFocusController`], reversible `Cycle` / bounded `Contained` / `Once` / `None`
//!    tab stepping, IME protection, `Tunnel -> Bubble` handled short-circuiting, and ProGPU 6-bit
//!    modifier involution parity.
//! 4. **State-machine transitions** ([`state_machine`]): kernel-verified `CommonControl`,
//!    `FocusVisual`, `ModalDialog`, `AsyncView`, and `WizardFlow` machines implementing
//!    [`VerifiedStateMachine`], generic [`VerifiedMachineDriver`], custom runtime verification
//!    with checked XAML emission, orthogonal `VisualStateGroup` isolation, and live
//!    `VisualStateManager` hooks.
//! 5. **Proof-generated Rust & XAML bindings** ([`verified_bindings`], [`xaml_bindings`]):
//!    typed Rust enums/tables and checked XAML `<VisualStateGroup>` / `VerifiedSpec.*` attached
//!    properties in FerroUI's default XML namespace (`https://github.com/ferroui`), generated
//!    directly from Lean 4 proofs with zero-drift CI verification.
//!
//! # Examples
//!
//! ## Certified Non-Overlapping Layout & ProGPU Scissor Disjointness
//!
//! ```
//! use ferroui_verified::{arrange_dock, check_contained_in, check_non_overlapping, DockSide, LayoutRect};
//!
//! let container = LayoutRect::new(0, 0, 800, 600);
//! let layout = arrange_dock(
//!     container,
//!     true,
//!     &[(DockSide::Top, 800, 48), (DockSide::Left, 200, 552), (DockSide::Left, 0, 0)],
//! );
//! assert!(check_contained_in(layout.rects(), container).is_ok());
//! assert_eq!(check_non_overlapping(layout.rects()).unwrap().rect_count(), 3);
//! ```
//!
//! ## Coupled Modal Dialog State Machine & Focus Trap
//!
//! ```
//! use ferroui_verified::{
//!     FocusNode, KeyRouteOutcome, KeyRoutingInput, ModalDialogEvent, ModalDialogState,
//!     VerifiedFocusRouter, VerifiedModalFocusController, VerifiedNavMode,
//! };
//!
//! let nodes = vec![
//!     FocusNode { id: 1, tab_index: 0, tree_order: 0, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 1, modal_id: 0 },
//!     FocusNode { id: 2, tab_index: 0, tree_order: 1, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 2, modal_id: 10 },
//!     FocusNode { id: 3, tab_index: 1, tree_order: 2, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 2, modal_id: 10 },
//! ];
//! let mut ctrl = VerifiedModalFocusController::new(10, VerifiedFocusRouter::new(nodes));
//! assert_eq!(ctrl.active_modal(), None);
//! ctrl.dispatch_dialog_event(ModalDialogEvent::BeginOpen);
//! assert_eq!(ctrl.dispatch_dialog_event(ModalDialogEvent::Opened), Some(ModalDialogState::Open));
//! assert_eq!(ctrl.active_modal(), Some(10));
//! assert_eq!(ctrl.focused_id(), Some(2));
//! assert_eq!(ctrl.step_tab(VerifiedNavMode::Continue, true), Some(3));
//! assert_eq!(ctrl.step_tab(VerifiedNavMode::Continue, true), Some(2)); // trapped & cycles inside modal 10
//!
//! let ime_out = ctrl.route_key(&[], KeyRoutingInput {
//!     is_composing: true,
//!     key_code: 9,
//!     modifier_mask: 0,
//!     tunnel_handled: false,
//!     bubble_handled: false,
//!     is_nav_key: true,
//! });
//! assert_eq!(ime_out, KeyRouteOutcome::ImeProcessed);
//! ```
//!
//! ## Checked XAML Validation Against Lean 4 Proofs
//!
//! ```
//! use ferroui_verified::{VerifiedXamlBinder, GENERATED_LAYOUT_AND_FOCUS_XAML};
//!
//! let report = VerifiedXamlBinder::validate_xaml_document(GENERATED_LAYOUT_AND_FOCUS_XAML).unwrap();
//! assert_eq!(report.layout_specs_checked, 3);
//! assert_eq!(report.focus_specs_checked, 2);
//! assert_eq!(report.state_machine_specs_checked, 1);
//! ```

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
    handled_events_too_fires, progpu_modifiers_to_ferro, remap_ferro_key_modifiers, remap_progpu_modifiers,
    route_key_event, tab_step_index, FocusNode, KeyRouteOutcome, KeyRoutingInput, KeyShortcutSpec,
    VerifiedFocusRouter, VerifiedModalFocusController, VerifiedNavMode,
};
pub use layout::{
    arrange_dock, arrange_grid, arrange_stack, arrange_wrap, check_contained_in,
    check_ferro_rects_contained_and_non_overlapping, check_non_overlapping, check_non_overlapping_bool,
    ferro_rect_contained_in, ferro_rects_disjoint, grid_cell_rect, track_offset, try_arrange_dock, try_arrange_stack,
    verify_layoutables_non_overlapping, verify_panel_children_non_overlapping, DockSide, GridCellSpec, LayoutRect,
    LayoutViolation, NonOverlappingLayout, NonOverlappingWitness, ProGpuClipRect,
};
pub use state_machine::{
    attach_verified_visual_states, go_to_verified_state, visual_transition_score, CustomStateMachineSpec,
    CustomTransitionRule, OrthogonalGroupStateMap, StateMachineViolation, VerifiedCustomMachine, VerifiedMachineDriver,
};
pub use verified_bindings::{
    find_state_machine_desc, AsyncViewEvent, AsyncViewState, CommonControlEvent, CommonControlState,
    FocusVisualEvent, FocusVisualState, ModalDialogEvent, ModalDialogState, StateMachineDesc, TransitionDesc,
    VerifiedStateMachine, VerifiedTheoremRef, WizardFlowEvent, WizardFlowState, ALL_VERIFIED_STATE_MACHINES,
    CERTIFIED_THEOREMS, GENERATED_LAYOUT_AND_FOCUS_XAML, GENERATED_STATE_MACHINES_XAML, LAYOUT_MAX_PASSES,
    LEAN_TOOLCHAIN, VALID_FOCUS_SPEC_IDS, VALID_LAYOUT_SPEC_IDS, VALID_STATE_MACHINE_SPEC_IDS,
    VERIFIED_SPEC_SCHEMA_VERSION, VERIFIED_XAML_NAMESPACE,
};
pub use xaml_bindings::{
    register_markup_types, LiveTreeReport, LiveTreeViolation, VerifiedSpec, VerifiedXamlBinder, VerifiedXamlReport,
    XamlSpecViolation, ASSEMBLY,
};

#[cfg(feature = "xaml")]
pub use xaml_bindings::runtime_loader::{load_and_verify_xaml, load_and_verify_xaml_with_layout, VerifiedXamlLoadError};

/// Registers `FerroUI.Verified` XAML attached properties (`VerifiedSpec.*`) in FerroUI's type
/// and markup registries. Safe and idempotent to call multiple times.
pub fn register_types() {
    register_markup_types();
}
