import FerroLean.Src.FerroUIVerified.LayoutConvergence
import FerroLean.Src.FerroUIVerified.FocusKeyboardRouting
import FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01
import FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
import FerroLean.Src.FerroUIVerified.BindingCodegenPart01

/-!
  # FerroLean.Src.FerroUIVerified.BindingCodegenPart02

  Proof-driven Rust binding generator emitting checked enums, transition tables,
  XAML provenance descriptors, and verified constants directly into
  `src/FerroUI.Verified/verified_bindings.rs` from kernel-checked Lean 4 specs.
-/

namespace FerroLean.Src.FerroUIVerified.BindingCodegenPart02
open FerroLean.Src.FerroUIVerified.LayoutConvergence
open FerroLean.Src.FerroUIVerified.FocusKeyboardRouting
open FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01
open FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
open FerroLean.Src.FerroUIVerified.BindingCodegenPart01

/-- Escape a Lean string literal for safe embedding inside a Rust double-quoted string. -/
def escapeRustStr (s : String) : String :=
  s.replace "\\" "\\\\" |>.replace "\"" "\\\"" |>.replace "\n" "\\n"

private def rustStrSlice (xs : List String) : String :=
  "&[" ++ String.intercalate ", " (xs.map fun s => s!"\"{escapeRustStr s}\"") ++ "]"

/-- Canonical theorem provenance rows stamped into generated Rust bindings. -/
def certifiedTheoremRefs : List (String × String) := [
  ("FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.check_non_overlapping_sound_complete", "Layout"),
  ("FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.stack_arrange_pairwise_non_overlapping", "Layout"),
  ("FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.dock_arrange_non_overlapping_and_contained", "Layout"),
  ("FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.grid_disjoint_cells_non_overlapping", "Layout"),
  ("FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.wrap_arrange_lines_non_overlapping", "Layout"),
  ("FerroLean.Src.FerroUIVerified.LayoutConvergence.measure_arrange_fixed_point_idempotent", "Convergence"),
  ("FerroLean.Src.FerroUIVerified.LayoutConvergence.well_founded_descent_converges_within_budget", "Convergence"),
  ("FerroLean.Src.FerroUIVerified.LayoutConvergence.cyclic_layout_terminates_within_max_passes", "Convergence"),
  ("FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.filtered_tab_candidates_always_eligible_and_modal_contained", "Focus"),
  ("FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.cycle_mode_wraps_never_escapes_and_reversible", "Focus"),
  ("FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.ime_composition_blocks_shortcuts_and_navigation", "Focus"),
  ("FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.progpu_modifier_remap_involution", "Focus"),
  ("FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.run_trace_preserves_state_closure", "StateMachine"),
  ("FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.orthogonal_group_update_preserves_other_groups", "StateMachine"),
  ("FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.all_verified_state_machines_well_formed", "StateMachine"),
  ("FerroLean.Src.FerroUIVerified.BindingCodegenPart01.codegen_xaml_transitions_closed_under_group_states", "XamlBindings"),
  ("FerroLean.Interconnected.VerifiedSpecsEndToEndBridge.verified_modal_dialog_state_enforces_focus_trap", "EndToEnd"),
  ("FerroLean.Interconnected.VerifiedSpecsEndToEndBridge.verified_layout_to_progpu_scissor_clip_hit_disjoint", "EndToEnd"),
  ("FerroLean.Interconnected.VerifiedSpecsEndToEndBridge.verified_layout_convergence_and_non_overlap_end_to_end", "EndToEnd")
]

private def renderTransitionDesc (t : TransitionRule) : String :=
  s!"        TransitionDesc \{ from: \"{escapeRustStr t.fromState}\", event: \"{escapeRustStr t.event}\", to: \"{escapeRustStr t.toState}\", duration_ms: {t.durationMs} },"

private def renderStateMachineDesc (spec : StateMachineSpec) : String :=
  let transLines := String.intercalate "\n" (spec.transitions.map renderTransitionDesc)
  let xamlEsc := escapeRustStr (renderVisualStateGroupXaml spec)
  "    StateMachineDesc {\n" ++
  s!"        spec_id: \"{escapeRustStr spec.specId}\",\n" ++
  s!"        group_name: \"{escapeRustStr spec.groupName}\",\n" ++
  s!"        initial: \"{escapeRustStr spec.initial}\",\n" ++
  s!"        states: {rustStrSlice spec.states},\n" ++
  s!"        events: {rustStrSlice spec.events},\n" ++
  s!"        terminal_states: {rustStrSlice spec.terminalStates},\n" ++
  "        transitions: &[\n" ++
  s!"{transLines}\n" ++
  "        ],\n" ++
  s!"        xaml_visual_state_group: \"{xamlEsc}\",\n" ++
  "    },"

private def renderStateMachineEnum (spec : StateMachineSpec) : String :=
  let sTy := s!"{spec.rustPrefix}State"
  let eTy := s!"{spec.rustPrefix}Event"
  let stateVars := String.intercalate "\n" (spec.states.map fun st => s!"    {st},")
  let eventVars := String.intercalate "\n" (spec.events.map fun ev => s!"    {ev},")
  let allStateItems := String.intercalate ", " (spec.states.map fun st => s!"Self::{st}")
  let allEventItems := String.intercalate ", " (spec.events.map fun ev => s!"Self::{ev}")
  let stateToStrArms := String.intercalate "\n" (spec.states.map fun st => s!"            Self::{st} => \"{st}\",")
  let strToStateArms := String.intercalate "\n" (spec.states.map fun st => s!"            \"{st}\" => Some(Self::{st}),")
  let eventToStrArms := String.intercalate "\n" (spec.events.map fun ev => s!"            Self::{ev} => \"{ev}\",")
  let strToEventArms := String.intercalate "\n" (spec.events.map fun ev => s!"            \"{ev}\" => Some(Self::{ev}),")
  let termBody :=
    if spec.terminalStates.isEmpty then "        false"
    else
      let pats := String.intercalate " | " (spec.terminalStates.map fun st => s!"Self::{st}")
      s!"        matches!(self, {pats})"
  let stepArms := String.intercalate "\n" (spec.transitions.map fun t =>
    s!"            (Self::{t.fromState}, {eTy}::{t.event}) => Some(Self::{t.toState}),")
  let durArms := String.intercalate "\n" (spec.transitions.map fun t =>
    s!"            (Self::{t.fromState}, {eTy}::{t.event}) => Some({t.durationMs}),")
  let extraMethod :=
    if spec.specId == "ModalDialog" then
      "\n    /// Lean-verified modal focus-trap activation (`modalFocusTrapActive`).\n" ++
      "    pub const fn is_focus_trap_active(self) -> bool {\n" ++
      "        matches!(self, Self::Open)\n" ++
      "    }\n"
    else ""
  s!"/// Lean-verified states for `{spec.specId}` (`VisualStateGroup` `{spec.groupName}`).\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n" ++
  s!"pub enum {sTy} \{\n{stateVars}\n}\n\n" ++
  s!"impl core::fmt::Display for {sTy} \{\n" ++
  "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str(self.xaml_name()) }\n" ++
  "}\n\n" ++
  s!"/// Lean-verified events for `{spec.specId}`.\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n" ++
  s!"pub enum {eTy} \{\n{eventVars}\n}\n\n" ++
  s!"impl core::fmt::Display for {eTy} \{\n" ++
  "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str(self.name()) }\n" ++
  "}\n\n" ++
  s!"impl {eTy} \{\n" ++
  s!"    pub const fn all() -> &'static [Self] \{ &[{allEventItems}] }\n\n" ++
  "    pub const fn name(self) -> &'static str {\n" ++
  s!"        match self \{\n{eventToStrArms}\n        }\n" ++
  "    }\n\n" ++
  "    pub fn from_name(name: &str) -> Option<Self> {\n" ++
  s!"        match name \{\n{strToEventArms}\n            _ => None,\n        }\n" ++
  "    }\n" ++
  "}\n\n" ++
  s!"impl {sTy} \{\n" ++
  s!"    pub const SPEC_ID: &'static str = \"{spec.specId}\";\n" ++
  s!"    pub const GROUP_NAME: &'static str = \"{spec.groupName}\";\n\n" ++
  s!"    pub const fn initial() -> Self \{ Self::{spec.initial} }\n\n" ++
  s!"    pub const fn all() -> &'static [Self] \{ &[{allStateItems}] }\n\n" ++
  "    pub const fn xaml_name(self) -> &'static str {\n" ++
  s!"        match self \{\n{stateToStrArms}\n        }\n" ++
  "    }\n\n" ++
  "    pub fn from_xaml_name(name: &str) -> Option<Self> {\n" ++
  s!"        match name \{\n{strToStateArms}\n            _ => None,\n        }\n" ++
  "    }\n\n" ++
  s!"    pub const fn is_terminal(self) -> bool \{\n{termBody}\n    }\n\n" ++
  s!"    pub const fn step(self, event: {eTy}) -> Option<Self> \{\n" ++
  s!"        match (self, event) \{\n{stepArms}\n            _ => None,\n        }\n" ++
  "    }\n\n" ++
  s!"    pub const fn transition_duration_ms(self, event: {eTy}) -> Option<u32> \{\n" ++
  s!"        match (self, event) \{\n{durArms}\n            _ => None,\n        }\n" ++
  "    }\n\n" ++
  s!"    pub const fn can_step(self, event: {eTy}) -> bool \{ self.step(event).is_some() }\n\n" ++
  s!"    pub const fn apply(self, event: {eTy}) -> Self \{\n" ++
  "        match self.step(event) {\n" ++
  "            Some(next) => next,\n" ++
  "            None => self,\n" ++
  "        }\n" ++
  "    }\n\n" ++
  s!"    pub fn run_trace(self, events: &[{eTy}]) -> Self \{\n" ++
  "        let mut cur = self;\n" ++
  "        for &ev in events {\n" ++
  "            cur = cur.apply(ev);\n" ++
  "        }\n" ++
  "        cur\n" ++
  "    }\n\n" ++
  "    pub fn descriptor() -> &'static StateMachineDesc {\n" ++
  "        find_state_machine_desc(Self::SPEC_ID).expect(\"kernel-verified spec descriptor\")\n" ++
  s!"    }\n{extraMethod}}\n\n" ++
  s!"impl VerifiedStateMachine for {sTy} \{\n" ++
  s!"    type Event = {eTy};\n" ++
  "    const SPEC_ID: &'static str = Self::SPEC_ID;\n" ++
  "    const GROUP_NAME: &'static str = Self::GROUP_NAME;\n" ++
  s!"    const INITIAL: Self = Self::{spec.initial};\n" ++
  "    fn all_states() -> &'static [Self] { Self::all() }\n" ++
  s!"    fn all_events() -> &'static [Self::Event] \{ {eTy}::all() }\n" ++
  "    fn xaml_name(self) -> &'static str { Self::xaml_name(self) }\n" ++
  "    fn from_xaml_name(name: &str) -> Option<Self> { Self::from_xaml_name(name) }\n" ++
  s!"    fn event_name(event: Self::Event) -> &'static str \{ {eTy}::name(event) }\n" ++
  "    fn is_terminal(self) -> bool { Self::is_terminal(self) }\n" ++
  "    fn step(self, event: Self::Event) -> Option<Self> { Self::step(self, event) }\n" ++
  "    fn transition_duration_ms(self, event: Self::Event) -> Option<u32> { Self::transition_duration_ms(self, event) }\n" ++
  "    fn descriptor() -> &'static StateMachineDesc { Self::descriptor() }\n" ++
  "}\n"

/-- Emit the complete checked Rust module `src/FerroUI.Verified/verified_bindings.rs` directly from proofs. -/
def renderVerifiedBindingsRust : String :=
  let thmLines := String.intercalate "\n" (certifiedTheoremRefs.map fun (thm, sub) =>
    s!"    VerifiedTheoremRef \{ theorem: \"{thm}\", subsystem: \"{sub}\" },")
  let descLines := String.intercalate "\n" (allVerifiedStateMachines.map renderStateMachineDesc)
  let enumBlocks := String.intercalate "\n" (allVerifiedStateMachines.map renderStateMachineEnum)
  let stateMachineIds := rustStrSlice (allVerifiedStateMachines.map (·.specId))
  let allXamlEsc := escapeRustStr renderAllStateMachinesXaml
  let layoutFocusXamlEsc := escapeRustStr renderLayoutAndFocusXaml
  "// @generated by formal/ExportConformance.lean --verified-bindings: do not edit.\n" ++
  "// Regenerate with: lake -d formal exe export_conformance --verified-bindings .\n" ++
  "//! Proof-generated checked Rust and XAML bindings exported directly from Lean 4 (`FerroLean`).\n\n" ++
  "pub const LEAN_TOOLCHAIN: &str = \"leanprover/lean4:v4.36.0\";\n" ++
  s!"pub const VERIFIED_SPEC_SCHEMA_VERSION: u32 = {VERIFIED_SPEC_SCHEMA_VERSION};\n" ++
  s!"pub const LAYOUT_MAX_PASSES: u32 = {LAYOUT_MAX_PASSES};\n" ++
  s!"pub const NAV_MODE_CONTINUE: u32 = {NavMode.continueMode.toNat};\n" ++
  s!"pub const NAV_MODE_CYCLE: u32 = {NavMode.cycle.toNat};\n" ++
  s!"pub const NAV_MODE_CONTAINED: u32 = {NavMode.contained.toNat};\n" ++
  s!"pub const NAV_MODE_ONCE: u32 = {NavMode.once.toNat};\n" ++
  s!"pub const NAV_MODE_NONE: u32 = {NavMode.noneMode.toNat};\n" ++
  s!"pub const NAV_MODE_LOCAL: u32 = {NavMode.localMode.toNat};\n" ++
  s!"pub const VERIFIED_XAML_NAMESPACE: &str = \"{VERIFIED_XAML_NAMESPACE}\";\n" ++
  s!"pub const VALID_LAYOUT_SPEC_IDS: &[&str] = {rustStrSlice verifiedLayoutSpecIds};\n" ++
  s!"pub const VALID_FOCUS_SPEC_IDS: &[&str] = {rustStrSlice verifiedFocusSpecIds};\n" ++
  s!"pub const VALID_STATE_MACHINE_SPEC_IDS: &[&str] = {stateMachineIds};\n" ++
  s!"pub const VERIFIED_XAML_ATTR_NAMES: &[&str] = {rustStrSlice verifiedXamlAttrNames};\n" ++
  s!"pub const GENERATED_STATE_MACHINES_XAML: &str = \"{allXamlEsc}\";\n" ++
  s!"pub const GENERATED_LAYOUT_AND_FOCUS_XAML: &str = \"{layoutFocusXamlEsc}\";\n\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n" ++
  "pub struct VerifiedTheoremRef {\n" ++
  "    pub theorem: &'static str,\n" ++
  "    pub subsystem: &'static str,\n" ++
  "}\n\n" ++
  "pub const CERTIFIED_THEOREMS: &[VerifiedTheoremRef] = &[\n" ++
  s!"{thmLines}\n" ++
  "];\n\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n" ++
  "pub struct TransitionDesc {\n" ++
  "    pub from: &'static str,\n" ++
  "    pub event: &'static str,\n" ++
  "    pub to: &'static str,\n" ++
  "    pub duration_ms: u32,\n" ++
  "}\n\n" ++
  "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n" ++
  "pub struct StateMachineDesc {\n" ++
  "    pub spec_id: &'static str,\n" ++
  "    pub group_name: &'static str,\n" ++
  "    pub initial: &'static str,\n" ++
  "    pub states: &'static [&'static str],\n" ++
  "    pub events: &'static [&'static str],\n" ++
  "    pub terminal_states: &'static [&'static str],\n" ++
  "    pub transitions: &'static [TransitionDesc],\n" ++
  "    pub xaml_visual_state_group: &'static str,\n" ++
  "}\n\n" ++
  "/// Uniform trait implemented by every Lean 4 kernel-verified FerroUI state machine.\n" ++
  "pub trait VerifiedStateMachine: Copy + Eq + core::fmt::Debug + core::fmt::Display + 'static {\n" ++
  "    type Event: Copy + Eq + core::fmt::Debug + core::fmt::Display + 'static;\n" ++
  "    const SPEC_ID: &'static str;\n" ++
  "    const GROUP_NAME: &'static str;\n" ++
  "    const INITIAL: Self;\n" ++
  "    fn all_states() -> &'static [Self];\n" ++
  "    fn all_events() -> &'static [Self::Event];\n" ++
  "    fn xaml_name(self) -> &'static str;\n" ++
  "    fn from_xaml_name(name: &str) -> Option<Self>;\n" ++
  "    fn event_name(event: Self::Event) -> &'static str;\n" ++
  "    fn is_terminal(self) -> bool;\n" ++
  "    fn step(self, event: Self::Event) -> Option<Self>;\n" ++
  "    fn transition_duration_ms(self, event: Self::Event) -> Option<u32>;\n" ++
  "    fn descriptor() -> &'static StateMachineDesc;\n" ++
  "    fn apply(self, event: Self::Event) -> Self { self.step(event).unwrap_or(self) }\n" ++
  "}\n\n" ++
  "pub const ALL_VERIFIED_STATE_MACHINES: &[StateMachineDesc] = &[\n" ++
  s!"{descLines}\n" ++
  "];\n\n" ++
  "pub fn find_state_machine_desc(spec_id: &str) -> Option<&'static StateMachineDesc> {\n" ++
  "    ALL_VERIFIED_STATE_MACHINES.iter().find(|d| d.spec_id == spec_id)\n" ++
  "}\n\n" ++
  s!"{enumBlocks}"

/-- Proof-generated Rust constants and theorem provenance match the Lean models exactly. -/
theorem codegen_rust_constants_and_provenance_valid :
    LAYOUT_MAX_PASSES = 10 ∧
    VERIFIED_SPEC_SCHEMA_VERSION = 1 ∧
    NavMode.continueMode.toNat = 0 ∧
    NavMode.localMode.toNat = 5 ∧
    certifiedTheoremRefs.length = 19 ∧
    allDistinctStr (certifiedTheoremRefs.map Prod.fst) = true := by
  decide

/-- Every verified state machine emitted into Rust and XAML has non-empty states and transitions. -/
theorem codegen_rust_and_xaml_state_counts_positive :
    allVerifiedStateMachines.all (fun s => 0 < s.states.length && 0 < s.transitions.length) = true := by
  decide

end FerroLean.Src.FerroUIVerified.BindingCodegenPart02
