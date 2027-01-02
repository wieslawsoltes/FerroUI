import FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01

/-!
  # FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02

  Machine-checked concrete FerroUI UI state-machine specifications that are both
  kernel-verified for well-formedness / domain safety AND directly compiled into
  checked Rust enums/tables and checked XAML `<VisualStateGroup>` definitions
  (`src/FerroUI.Verified/state_machine.rs`):
  1. `commonControlSpec` (`CommonStates`: `Normal`, `PointerOver`, `Pressed`, `Disabled`)
  2. `focusVisualStateSpec` (`FocusStates`: `Unfocused`, `Focused`, `PointerFocused`)
  3. `modalDialogSpec` (`DialogStates`: `Closed`, `Opening`, `Open`, `Closing`, `Dismissed`)
  4. `asyncViewSpec` (`AsyncStates`: `Idle`, `Validating`, `Submitting`, `Succeeded`, `Failed`)
  5. `wizardFlowSpec` (`WizardStates`: `Welcome`, `Configure`, `Review`, `Applying`, `Complete`, `Failed`)
-/

namespace FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
open FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01

/-- 1. Common Interactive Control `CommonStates` (`Button`, `ToggleButton`, `CheckBox`, etc.). -/
def commonControlSpec : StateMachineSpec := {
  specId := "CommonControl"
  rustPrefix := "CommonControl"
  groupName := "CommonStates"
  states := ["Normal", "PointerOver", "Pressed", "Disabled"]
  events := ["PointerEnter", "PointerExit", "PointerPress", "PointerRelease", "Disable", "Enable"]
  initial := "Normal"
  terminalStates := []
  transitions := [
    ⟨"Normal",      "PointerEnter",   "PointerOver", 100⟩,
    ⟨"Normal",      "PointerPress",   "Pressed",      50⟩,
    ⟨"Normal",      "Disable",        "Disabled",    120⟩,
    ⟨"PointerOver", "PointerExit",    "Normal",      100⟩,
    ⟨"PointerOver", "PointerPress",   "Pressed",      50⟩,
    ⟨"PointerOver", "Disable",        "Disabled",    120⟩,
    ⟨"Pressed",     "PointerRelease", "PointerOver",  80⟩,
    ⟨"Pressed",     "PointerExit",    "Normal",      100⟩,
    ⟨"Pressed",     "Disable",        "Disabled",    120⟩,
    ⟨"Disabled",    "Enable",         "Normal",      120⟩
  ]
}

/-- 2. Orthogonal `FocusStates` group matching WinUI/FerroUI focus visual states. -/
def focusVisualStateSpec : StateMachineSpec := {
  specId := "FocusVisual"
  rustPrefix := "FocusVisual"
  groupName := "FocusStates"
  states := ["Unfocused", "Focused", "PointerFocused"]
  events := ["FocusKeyboard", "FocusPointer", "Blur"]
  initial := "Unfocused"
  terminalStates := []
  transitions := [
    ⟨"Unfocused",      "FocusKeyboard", "Focused",        80⟩,
    ⟨"Unfocused",      "FocusPointer",  "PointerFocused", 80⟩,
    ⟨"Focused",        "FocusPointer",  "PointerFocused", 60⟩,
    ⟨"Focused",        "Blur",          "Unfocused",      80⟩,
    ⟨"PointerFocused", "FocusKeyboard", "Focused",        60⟩,
    ⟨"PointerFocused", "Blur",          "Unfocused",      80⟩
  ]
}

/-- 3. Modal Dialog Lifecycle state machine paired with modal focus trap enforcement. -/
def modalDialogSpec : StateMachineSpec := {
  specId := "ModalDialog"
  rustPrefix := "ModalDialog"
  groupName := "DialogStates"
  states := ["Closed", "Opening", "Open", "Closing", "Dismissed"]
  events := ["BeginOpen", "Opened", "BeginClose", "CloseCompleted", "Reopen"]
  initial := "Closed"
  terminalStates := ["Dismissed"]
  transitions := [
    ⟨"Closed",    "BeginOpen",      "Opening",   150⟩,
    ⟨"Opening",   "Opened",         "Open",      150⟩,
    ⟨"Opening",   "BeginClose",     "Closing",   120⟩,
    ⟨"Open",      "BeginClose",     "Closing",   150⟩,
    ⟨"Closing",   "CloseCompleted", "Dismissed", 150⟩,
    ⟨"Dismissed", "Reopen",         "Opening",   150⟩
  ]
}

/-- 4. Async Loadable View / Form submission workflow state machine. -/
def asyncViewSpec : StateMachineSpec := {
  specId := "AsyncView"
  rustPrefix := "AsyncView"
  groupName := "AsyncStates"
  states := ["Idle", "Validating", "Submitting", "Succeeded", "Failed"]
  events := ["Validate", "ValidationPassed", "ValidationFailed", "SubmitSucceeded", "SubmitFailed", "Cancel", "Reset"]
  initial := "Idle"
  terminalStates := []
  transitions := [
    ⟨"Idle",       "Validate",         "Validating",  80⟩,
    ⟨"Validating", "ValidationPassed", "Submitting", 100⟩,
    ⟨"Validating", "ValidationFailed", "Failed",     100⟩,
    ⟨"Validating", "Cancel",           "Idle",        80⟩,
    ⟨"Submitting", "SubmitSucceeded",  "Succeeded",  150⟩,
    ⟨"Submitting", "SubmitFailed",     "Failed",     150⟩,
    ⟨"Submitting", "Cancel",           "Idle",       100⟩,
    ⟨"Succeeded",  "Reset",            "Idle",       120⟩,
    ⟨"Failed",     "Reset",            "Idle",       120⟩,
    ⟨"Failed",     "Validate",         "Validating",  80⟩
  ]
}

/-- 5. Multi-Step Wizard navigation state machine (`Welcome -> Configure -> Review -> Applying -> Complete`). -/
def wizardFlowSpec : StateMachineSpec := {
  specId := "WizardFlow"
  rustPrefix := "WizardFlow"
  groupName := "WizardStates"
  states := ["Welcome", "Configure", "Review", "Applying", "Complete", "Failed"]
  events := ["Next", "Back", "Apply", "ApplySucceeded", "ApplyFailed", "Retry", "Reset"]
  initial := "Welcome"
  terminalStates := ["Complete"]
  transitions := [
    ⟨"Welcome",   "Next",           "Configure", 160⟩,
    ⟨"Configure", "Back",           "Welcome",   160⟩,
    ⟨"Configure", "Next",           "Review",    160⟩,
    ⟨"Review",    "Back",           "Configure", 160⟩,
    ⟨"Review",    "Apply",          "Applying",  120⟩,
    ⟨"Applying",  "ApplySucceeded", "Complete",  180⟩,
    ⟨"Applying",  "ApplyFailed",    "Failed",    150⟩,
    ⟨"Failed",    "Retry",          "Applying",  120⟩,
    ⟨"Failed",    "Back",           "Review",    160⟩,
    ⟨"Failed",    "Reset",          "Welcome",   160⟩
  ]
}

/-- Canonical catalog of all kernel-verified FerroUI state machines emitted to Rust & XAML. -/
def allVerifiedStateMachines : List StateMachineSpec := [
  commonControlSpec,
  focusVisualStateSpec,
  modalDialogSpec,
  asyncViewSpec,
  wizardFlowSpec
]

/-- Modal focus trap predicate: focus containment is active iff dialog is in `Open`. -/
def modalFocusTrapActive (dialogState : String) : Bool :=
  dialogState == "Open"

private theorem mk_wf (spec : StateMachineSpec)
    (h1 : hasUniqueStates spec = true)
    (h2 : isStateClosed spec = true)
    (h3 : isDeterministic spec = true)
    (h4 : allStatesReachable spec = true)
    (h5 : deadlockFreeNonTerminal spec = true) :
    isWellFormedSpec spec = true := by
  simp [isWellFormedSpec, h1, h2, h3, h4, h5]

private theorem wf_common_control : isWellFormedSpec commonControlSpec = true :=
  mk_wf commonControlSpec (by decide) (by decide) (by decide) (by decide) (by decide)

private theorem wf_focus_visual : isWellFormedSpec focusVisualStateSpec = true :=
  mk_wf focusVisualStateSpec (by decide) (by decide) (by decide) (by decide) (by decide)

private theorem wf_modal_dialog : isWellFormedSpec modalDialogSpec = true :=
  mk_wf modalDialogSpec (by decide) (by decide) (by decide) (by decide) (by decide)

private theorem wf_async_view : isWellFormedSpec asyncViewSpec = true :=
  mk_wf asyncViewSpec (by decide) (by decide) (by decide) (by decide) (by decide)

private theorem wf_wizard_flow : isWellFormedSpec wizardFlowSpec = true :=
  mk_wf wizardFlowSpec (by decide) (by decide) (by decide) (by decide) (by decide)

/-- **Universal Well-Formedness Theorem**: ALL 5 verified FerroUI state machines satisfy
    unique states/events, state closure, strict determinism, 100% reachability from initial,
    and deadlock-freedom on every non-terminal state, with pairwise-distinct spec IDs and group names! -/
theorem all_verified_state_machines_well_formed :
    allVerifiedStateMachines.all isWellFormedSpec = true ∧
    allDistinctStr (allVerifiedStateMachines.map (·.specId)) = true ∧
    allDistinctStr (allVerifiedStateMachines.map (·.groupName)) = true ∧
    allVerifiedStateMachines.length = 5 := by
  refine ⟨?_, by decide, by decide, rfl⟩
  simp [allVerifiedStateMachines, wf_common_control, wf_focus_visual, wf_modal_dialog,
    wf_async_view, wf_wizard_flow]

/-- **CommonControl Disabled-Absorption Safety Law**:
    While `Disabled`, pointer hover/press/release events are rejected (`none`) — a disabled
    control can NEVER enter `Pressed` or `PointerOver`, and `Enable` restores `Normal`. -/
theorem common_control_disabled_absorbs_pointer_events :
    stepSpec commonControlSpec "Disabled" "PointerEnter" = none ∧
    stepSpec commonControlSpec "Disabled" "PointerPress" = none ∧
    stepSpec commonControlSpec "Disabled" "PointerRelease" = none ∧
    stepSpec commonControlSpec "Disabled" "Enable" = some "Normal" ∧
    stepSpec commonControlSpec "Pressed" "Disable" = some "Disabled" := by
  decide

/-- **ModalDialog Focus-Trap & Re-Entry Safety Law**:
    - Focus trap activates iff state is `Open`.
    - `Closed` cannot jump directly to `Open` or `Closing`.
    - `Open` rejects `BeginOpen` (no double-open) and transitions only via `BeginClose -> Closing`. -/
theorem modal_dialog_focus_trap_and_lifecycle_safe :
    modalFocusTrapActive "Open" = true ∧
    modalFocusTrapActive "Closed" = false ∧
    modalFocusTrapActive "Dismissed" = false ∧
    stepSpec modalDialogSpec "Closed" "Opened" = none ∧
    stepSpec modalDialogSpec "Closed" "BeginClose" = none ∧
    stepSpec modalDialogSpec "Open" "BeginOpen" = none ∧
    runTrace modalDialogSpec "Closed" ["BeginOpen", "Opened"] = "Open" ∧
    runTrace modalDialogSpec "Open" ["BeginClose", "CloseCompleted"] = "Dismissed" := by
  decide

/-- **AsyncView Double-Submit Prevention & Recovery Law**:
    `Submitting` rejects re-validation (`Validate`), and both `Succeeded` and `Failed`
    cleanly recover to `Idle` via `Reset` (and `Failed` may retry via `Validate`). -/
theorem async_view_prevents_double_submit_and_allows_recovery :
    stepSpec asyncViewSpec "Submitting" "Validate" = none ∧
    stepSpec asyncViewSpec "Idle" "SubmitSucceeded" = none ∧
    stepSpec asyncViewSpec "Succeeded" "Reset" = some "Idle" ∧
    stepSpec asyncViewSpec "Failed" "Reset" = some "Idle" ∧
    stepSpec asyncViewSpec "Failed" "Validate" = some "Validating" := by
  decide

/-- **WizardFlow Backward-Safety & Guarded Completion Law**:
    - Editable steps (`Configure`, `Review`) always allow `Back`.
    - Neither `Welcome` nor `Configure` can jump directly to `Complete` or `Applying`
      without passing through `Review -> Applying -> Complete`. -/
theorem wizard_flow_backward_safe_and_guarded_completion :
    stepSpec wizardFlowSpec "Configure" "Back" = some "Welcome" ∧
    stepSpec wizardFlowSpec "Review" "Back" = some "Configure" ∧
    stepSpec wizardFlowSpec "Welcome" "Apply" = none ∧
    stepSpec wizardFlowSpec "Welcome" "ApplySucceeded" = none ∧
    stepSpec wizardFlowSpec "Configure" "Apply" = none ∧
    stepSpec wizardFlowSpec "Configure" "ApplySucceeded" = none ∧
    runTrace wizardFlowSpec "Welcome" ["Next", "Next", "Apply", "ApplySucceeded"] = "Complete" := by
  decide

end FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
