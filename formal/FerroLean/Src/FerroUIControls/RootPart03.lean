import FerroLean.Src.FerroUIControls.RootPart02

/-!
  # FerroLean.Src.FerroUIControls.RootPart03
-/

namespace FerroLean.Src.FerroUIControls.RootPart03
open FerroLean.Src.FerroUIControls.RootPart02

/-- **Extended Viewport Containment & Constant-Window Redistribution Theorem**:
    For any valid viewport `0 ≤ vpStart ≤ vpEnd ≤ bounds` and `buffer ≥ 0`:
    1. `0 ≤ extStart ≤ vpStart ≤ vpEnd ≤ extEnd ≤ bounds`
    2. `extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer)`! -/
theorem extended_viewport_containment_and_width
    (vpStart vpEnd bounds buffer : Int)
    (h0 : 0 ≤ vpStart) (h1 : vpStart ≤ vpEnd) (h2 : vpEnd ≤ bounds) (hb : 0 ≤ buffer) :
    let (extStart, extEnd) := extendedViewport vpStart vpEnd bounds buffer
    0 ≤ extStart ∧ extStart ≤ vpStart ∧ vpStart ≤ vpEnd ∧ vpEnd ≤ extEnd ∧ extEnd ≤ bounds ∧
    extEnd - extStart = min bounds ((vpEnd - vpStart) + 2 * buffer) := by
  simp only [extendedViewport]
  omega

/-- **BUG B7 (`virtualizing_stack_panel.rs:1399`)**:
    Initializing `u := anchorU` and immediately testing `u ≤ anchorU` is a tautology (`True`),
    whereas testing `u ≤ viewportUStart` is `False` whenever `anchorU > viewportUStart`! -/
theorem virtualizing_stack_anchor_tautology_vs_viewport (anchorU vpStart : Int) (h : anchorU > vpStart) :
    (anchorU ≤ anchorU) ∧ ¬ (anchorU ≤ vpStart) := by omega

/-- Model of `src/FerroUI.Controls/modal_surfaces.rs` (#2037):
    `open` removes any prior occurrence of `s` and pushes `s` onto the top of the stack;
    `close` removes all occurrences of `s` idempotently; empty stack yields no bounding surface. -/
def openModalSurface (stack : List Nat) (s : Nat) : List Nat :=
  (stack.filter (fun x => x != s)) ++ [s]

def closeModalSurface (stack : List Nat) (s : Nat) : List Nat :=
  stack.filter (fun x => x != s)

def topModalSurface (stack : List Nat) : Option Nat :=
  stack.getLast?

theorem modal_surfaces_stack_dedup_close_and_topmost (stack : List Nat) (s : Nat) :
    topModalSurface (openModalSurface stack s) = some s ∧
    closeModalSurface (openModalSurface stack s) s = closeModalSurface stack s ∧
    closeModalSurface (closeModalSurface stack s) s = closeModalSurface stack s ∧
    topModalSurface [] = none := by
  unfold openModalSurface closeModalSurface topModalSurface
  refine ⟨?_, ?_, ?_, rfl⟩
  · simp [List.getLast?_append]
  · simp [List.filter_append, List.filter_filter]
  · simp [List.filter_filter]

/-- `BackNavigation` (`back_navigation.rs`, #1824):
    a platform back request is consumed by a registered navigation control iff the application did
    not already handle `BackRequested`, `IsBackGestureEnabled` is true, and a target can go back;
    cancelling an interactive back gesture clears any in-flight gesture target idempotently. -/
def navControlTakesBack (appHandled isBackGestureEnabled hasTarget : Bool) : Bool :=
  !appHandled && isBackGestureEnabled && hasTarget

def cancelBackGesture (activeTarget : Option Nat) : Option Nat :=
  let _ := activeTarget
  none

theorem back_navigation_dispatch_priority_and_enable_guard
    (appHandled isBackGestureEnabled hasTarget : Bool) (activeTarget : Option Nat) :
    navControlTakesBack true isBackGestureEnabled hasTarget = false ∧
    navControlTakesBack appHandled false hasTarget = false ∧
    navControlTakesBack false true true = true ∧
    cancelBackGesture activeTarget = none ∧
    cancelBackGesture (cancelBackGesture activeTarget) = none := by
  cases appHandled <;> cases isBackGestureEnabled <;> cases hasTarget <;>
    simp [navControlTakesBack, cancelBackGesture]
/-- `src/FerroUI.Controls/density_style.rs` (`DensityStyle`, #1330):
    `Normal = 0` and `Compact = 1` are distinct discriminants and clamping raw tags
    into `[0, 1]` is bounded and idempotent. -/
def clampDensityStyleTag (raw : Int) : Int :=
  if raw ≤ 0 then 0 else 1

theorem density_style_discriminants_valid (raw : Int) :
    (0 : Int) ≠ 1 ∧
    0 ≤ clampDensityStyleTag raw ∧
    clampDensityStyleTag raw ≤ 1 ∧
    clampDensityStyleTag (clampDensityStyleTag raw) = clampDensityStyleTag raw := by
  unfold clampDensityStyleTag
  split <;> omega

/-- `NavigationView` overlaying pane shadow and title bar padding (`navigation_view_pane_shadow.rs`,
    `navigation_view.rs`, #1394):
    settling to `overlaying` yields opacity `1` (or `0` when closing) and clears a pending shadow
    removal iff closing; title bar `TopPadding` is non-zero only when auto-padding is enabled, the
    window extends into decorations, is not full screen, and the view sits at the top. -/
def paneShadowSettle (overlaying clearPending : Bool) : Nat × Bool × Bool :=
  let opacity := if overlaying then 1 else 0
  let clearsShadow := !overlaying && clearPending
  let nextClearPending := if !overlaying then false else clearPending
  (opacity, clearsShadow, nextClearPending)

def titleBarTopPadding (autoEnabled extended fullScreen atTop : Bool) (marginTop : Nat) : Nat :=
  if autoEnabled && extended && !fullScreen && atTop then marginTop else 0

theorem navigation_view_pane_shadow_and_title_bar_padding_postconditions
    (overlaying clearPending autoEnabled extended fullScreen atTop : Bool) (marginTop : Nat) :
    (paneShadowSettle true clearPending).1 = 1 ∧
    (paneShadowSettle true clearPending).2.1 = false ∧
    (paneShadowSettle false clearPending).1 = 0 ∧
    (paneShadowSettle false true).2.1 = true ∧
    (paneShadowSettle false clearPending).2.2 = false ∧
    (paneShadowSettle overlaying clearPending).1 ≤ 1 ∧
    titleBarTopPadding false extended fullScreen atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled false fullScreen atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended true atTop marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended fullScreen false marginTop = 0 ∧
    titleBarTopPadding autoEnabled extended fullScreen atTop marginTop ≤ marginTop := by
  cases overlaying <;> cases clearPending <;> cases autoEnabled <;> cases extended <;>
    cases fullScreen <;> cases atTop <;>
    simp [paneShadowSettle, titleBarTopPadding]

/-- `NavigationView` gamepad shoulder navigation (`navigation_view_events.rs`, `navigation_view.rs`,
    `key.rs`, `android_keyboard_device.rs`, #1394):
    `NavigationViewShoulderNavigationEnabled` (`0 = WhenSelectionFollowsFocus`, `1 = Always`,
    `2 = Never`) activates shoulder navigation iff `Always` or (`WhenSelectionFollowsFocus` and
    `selectionFollowsFocus`); `GamepadLeftShoulder = 200000` and `GamepadRightShoulder = 200001`
    are distinct, above the media key range (`100027`), and match Android `BUTTON_L1 = 102` /
    `BUTTON_R1 = 103` with unit step offsets `-1` / `+1`. -/
def shoulderNavActive (mode : Nat) (selectionFollowsFocus : Bool) : Bool :=
  match mode with
  | 0 => selectionFollowsFocus
  | 1 => true
  | _ => false

def androidShoulderKeyCode (keycode : Nat) : Option Nat :=
  if keycode == 102 then some 200000
  else if keycode == 103 then some 200001
  else none

def shoulderKeyOffset (key : Nat) : Int :=
  if key == 200000 then -1
  else if key == 200001 then 1
  else 0

theorem navigation_view_shoulder_navigation_mode_and_gamepad_keys (selectionFollowsFocus : Bool) :
    shoulderNavActive 0 selectionFollowsFocus = selectionFollowsFocus ∧
    shoulderNavActive 1 selectionFollowsFocus = true ∧
    shoulderNavActive 2 selectionFollowsFocus = false ∧
    androidShoulderKeyCode 102 = some 200000 ∧
    androidShoulderKeyCode 103 = some 200001 ∧
    shoulderKeyOffset 200000 = -1 ∧
    shoulderKeyOffset 200001 = 1 ∧
    100027 < (200000 : Nat) ∧ (200000 : Nat) < 200001 := by
  cases selectionFollowsFocus <;>
    simp [shoulderNavActive, androidShoulderKeyCode, shoulderKeyOffset]

/-- `NavigationView` gamepad regional XYFocus and `ItemsControl` inner-focus guard
    (`navigation_view.rs`, `items_control.rs`, #2447):
    - `itemsControlStepsContainer` only runs container-to-container stepping when the container
      itself is focused, or when the container is focusable outside XYFocus mode; non-focusable
      containers hosting inner controls (like HomePage cards) never trigger container scans.
    - `navViewContentDownChoice` stays within content (returning `inContent` or staying put) and
      never crosses sideways into pane items; `navViewPaneToContentEntry` falls back from aligned
      spatial hit -> last content focus -> cone-free nearest -> first focusable. -/
def itemsControlStepsContainer (containerFocused containerFocusable xyModeAllowed : Bool) : Bool :=
  containerFocused || (containerFocusable && !xyModeAllowed)

def navViewContentDownChoice (isGamepadOrRemote : Bool) (inContentTarget : Option Nat) : Option Nat :=
  if isGamepadOrRemote then inContentTarget else none

def navViewPaneToContentEntry (aligned lastFocus coneFree firstFocusable : Option Nat) : Option Nat :=
  aligned.orElse fun _ => lastFocus.orElse fun _ => coneFree.orElse fun _ => firstFocusable

theorem navigation_view_gamepad_region_and_items_control_focus_guards
    (xyModeAllowed : Bool) (t : Nat) :
    itemsControlStepsContainer false false xyModeAllowed = false ∧
    itemsControlStepsContainer false true true = false ∧
    itemsControlStepsContainer false true false = true ∧
    itemsControlStepsContainer true false xyModeAllowed = true ∧
    navViewContentDownChoice true (some t) = some t ∧
    navViewContentDownChoice true none = none ∧
    navViewContentDownChoice false (some t) = none ∧
    navViewPaneToContentEntry none none none (some t) = some t ∧
    navViewPaneToContentEntry none (some t) none none = some t := by
  cases xyModeAllowed <;>
    simp [itemsControlStepsContainer, navViewContentDownChoice, navViewPaneToContentEntry]

/-- Dialog, picker, and `NavigationPage` focus-visibility propagation and column stepping
    (`content_dialog.rs`, `combo_box.rs`, `date_picker.rs`, `time_picker.rs`,
    `calendar_date_picker.rs`, `navigation_page.rs`, #2446):
    - Opening via keyboard/gamepad (or from a `:focus-visible` trigger) preserves directional
      `:focus-visible` focus, whereas pointer opening (`false, false`) keeps `:focus-visible` off.
    - Closing via keyboard/gamepad (or from a `:focus-visible` control) restores `:focus-visible`,
      whereas pointer-only closing keeps `:focus-visible` off.
    - Stepping Left/Right across `count > 0` visible picker columns stays strictly in `[0, count)`.
    - `NavigationPage` back-key pop only fires when `stackDepth > 1` and no modal surface is open. -/
def focusVisibleOnOpen (openedViaKeyboard triggerFocusVisible : Bool) : Bool :=
  openedViaKeyboard || triggerFocusVisible

def focusVisibleOnClose (closedViaKeyboard focusedHasFocusVisible : Bool) : Bool :=
  closedViaKeyboard || focusedHasFocusVisible

def pickerColumnStep (idx count : Nat) (forward : Bool) : Nat :=
  if forward then
    if idx + 1 < count then idx + 1 else idx
  else
    if idx > 0 then idx - 1 else idx

def navPagePopBackAllowed (stackDepth : Nat) (hasOpenModalSurface : Bool) : Bool :=
  decide (stackDepth > 1) && !hasOpenModalSurface

theorem dialog_picker_navigation_focus_visibility_and_column_bounds
    (idx count : Nat) (hidx : idx < count) (forward : Bool) (depth : Nat) :
    focusVisibleOnOpen true false = true ∧
    focusVisibleOnOpen false true = true ∧
    focusVisibleOnOpen false false = false ∧
    focusVisibleOnClose true false = true ∧
    focusVisibleOnClose false true = true ∧
    focusVisibleOnClose false false = false ∧
    pickerColumnStep idx count forward < count ∧
    navPagePopBackAllowed 1 false = false ∧
    navPagePopBackAllowed depth true = false ∧
    navPagePopBackAllowed 2 false = true := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, rfl, ?_, rfl⟩
  · cases forward <;> simp [pickerColumnStep] <;> split <;> omega
  · simp [navPagePopBackAllowed]

/-- Focus engagement arrow/tab gating for `Calendar`, `RichEditBox`, `TextBox`, `NumberBox`,
    `Slider`, and `GridSplitter` (#2445):
    - A control handles arrow keys directly on keyboard or when engaged, and passes them to
      XYFocus when disengaged under gamepad/remote input.
    - `RichEditBox` / `TextBox` with `AcceptsTab=true` still leaves on `Ctrl+Tab` / `Ctrl+Shift+Tab`. -/
def engagedControlHandlesArrow (isGamepadOrRemote engagementEnabled xyAllowed engaged : Bool) : Bool :=
  !(isGamepadOrRemote && engagementEnabled && xyAllowed && !engaged)

def textEditorInsertsTab (acceptsTab hasCtrlAltOrMeta : Bool) : Bool :=
  acceptsTab && !hasCtrlAltOrMeta

/-- `src/FerroUI.Controls/calendar/calendar.rs` + `rich_edit_box.rs` + `number_box.rs` (#2445):
    disengaged gamepad/remote arrows pass through, engaged or keyboard arrows are handled
    directly, and `Ctrl+Tab` exits `AcceptsTab=true` editors. -/
theorem controls_focus_engagement_and_ctrl_tab_exit (engaged acceptsTab : Bool) :
    engagedControlHandlesArrow true true true false = false ∧
    engagedControlHandlesArrow true true true true = true ∧
    engagedControlHandlesArrow false true true engaged = true ∧
    textEditorInsertsTab acceptsTab true = false ∧
    textEditorInsertsTab true false = true := by
  cases engaged <;> cases acceptsTab <;> simp [engagedControlHandlesArrow, textEditorInsertsTab]

/-- Template arc visibility (`PART_Track` and `PART_Indicator`) in `ProgressRing`:
    both arcs are visible iff no animated visual host is rendering the ring. -/
def progressRingTemplateArcVisible (hosted : Bool) : Bool × Bool :=
  (!hosted, !hosted)

/-- `src/FerroUI.Controls/progress_ring.rs`: when hosted, both `PART_Track` and `PART_Indicator`
    are hidden together (eliminating double-drawn tracks), and both are restored when unhosted. -/
theorem progress_ring_hosted_template_arcs_visibility_sound (hosted : Bool) :
    progressRingTemplateArcVisible true = (false, false) ∧
    progressRingTemplateArcVisible false = (true, true) ∧
    (progressRingTemplateArcVisible hosted).1 = (progressRingTemplateArcVisible hosted).2 := by
  cases hosted <;> simp [progressRingTemplateArcVisible]

end FerroLean.Src.FerroUIControls.RootPart03
