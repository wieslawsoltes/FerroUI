/-!
  # FerroLean.Bindings.DotNet.WindowPlatforms

  A window of .NET can have a platform there, which FerroUI asks for the cursor, the decorations, the insets and the input pane
  (`native/src/members_windows.rs`). The window has it, and it has the window weakly.

  * The first platform of a window stays: a second one is not taken.
  * What the platform tells of its insets or its input pane reaches who hears it where the platform has said that it has them, and nobody else.
  * Nothing of it holds the window.
  * A popup it made goes once: with the root that got it, or at once when none did.
-/

namespace FerroLean.Bindings.DotNet.WindowPlatforms

/-- What the platform said it has (`ferro_avalonia_top_level_has_platform`). -/
structure Platform where
  insets : Bool
  inputPane : Bool
  deriving DecidableEq

structure Window where
  platform : Option Platform := none
  /-- What those who listen heard: the insets and the input pane, each with what it said. -/
  safeAreas : List Nat := []
  panes : List Nat := []

inductive Call where
  | hasPlatform (platform : Platform)
  | safeAreaChanged (padding : Nat)
  | inputPaneChanged (state : Nat)

def step (w : Window) : Call → Window
  | .hasPlatform platform => { w with platform := some (w.platform.getD platform) }
  | .safeAreaChanged padding => if (w.platform.map (·.insets)).getD false then { w with safeAreas := w.safeAreas ++ [padding] } else w
  | .inputPaneChanged state => if (w.platform.map (·.inputPane)).getD false then { w with panes := w.panes ++ [state] } else w

/-- The first platform stays, whatever comes after it. -/
theorem the_first_platform_stays (calls : List Call) : ∀ (w : Window) (platform : Platform), w.platform = some platform →
    (calls.foldl step w).platform = some platform := by
  induction calls with
  | nil => intro w platform is; exact is
  | cons call rest ih =>
    intro w platform is
    refine ih _ platform ?_
    cases call with
    | hasPlatform other => simp [step, is]
    | safeAreaChanged padding => simp only [step]; split <;> exact is
    | inputPaneChanged state => simp only [step]; split <;> exact is

/-- A platform without insets tells nobody of a safe area. -/
theorem without_insets_nobody_hears (calls : List Call) : ∀ (w : Window) (platform : Platform), w.platform = some platform → platform.insets = false →
    (calls.foldl step w).safeAreas = w.safeAreas := by
  induction calls with
  | nil => intro w platform _ _; rfl
  | cons call rest ih =>
    intro w platform is without
    have stays : (step w call).platform = some platform := the_first_platform_stays [call] w platform is
    rw [List.foldl_cons, ih _ platform stays without]
    cases call with
    | hasPlatform other => rfl
    | safeAreaChanged padding => simp [step, is, without]
    | inputPaneChanged state => simp only [step]; split <;> rfl

/-- With insets every change is heard, in order. -/
theorem with_insets_each_is_heard (paddings : List Nat) : ∀ (w : Window) (platform : Platform), w.platform = some platform → platform.insets = true →
    ((paddings.map Call.safeAreaChanged).foldl step w).safeAreas = w.safeAreas ++ paddings := by
  induction paddings with
  | nil => intro w platform _ _; simp
  | cons padding rest ih =>
    intro w platform is has
    have next : step w (.safeAreaChanged padding) = { w with safeAreas := w.safeAreas ++ [padding] } := by simp [step, is, has]
    rw [List.map_cons, List.foldl_cons, next, ih { w with safeAreas := w.safeAreas ++ [padding] } platform is has]
    simp

/-- What holds what, strongly: the window its platform, that its insets and its input pane. None of the three holds the window. -/
def holds : List (Nat × Nat) := [(3, 2), (2, 1), (2, 0)]

theorem nothing_holds_the_window : ∀ held ∈ holds, held.2 < held.1 ∧ held.2 ≠ 3 := by decide

/-- A popup the platform of a window made: it waits for its root, the root has it, or it is gone, so many times (`GivePopup`, `ElementClosed`). -/
inductive Popup where
  | waiting
  | ofRoot
  | gone (times : Nat)

inductive PopupCall where
  | give
  | unwanted
  | close

def Popup.step : Popup → PopupCall → Popup
  | .waiting, .give => .ofRoot
  | .waiting, .unwanted => .gone 1
  | .ofRoot, .close => .gone 1
  | popup, _ => popup

def Popup.goesOnce : Popup → Prop
  | .gone times => times = 1
  | _ => True

/-- Whatever is said of a popup, and however often, it goes once. -/
theorem a_popup_goes_once (calls : List PopupCall) : ∀ popup : Popup, popup.goesOnce → (calls.foldl Popup.step popup).goesOnce := by
  induction calls with
  | nil => intro popup is; exact is
  | cons call rest ih =>
    intro popup is
    refine ih _ ?_
    cases popup <;> cases call <;> first | exact is | rfl | trivial

/-- One that its root got goes when that closes, and one without a root goes at once. -/
theorem a_popup_goes_with_its_root : [PopupCall.give, .close].foldl Popup.step .waiting = .gone 1 ∧ [PopupCall.unwanted].foldl Popup.step .waiting = .gone 1 :=
  ⟨rfl, rfl⟩

end FerroLean.Bindings.DotNet.WindowPlatforms
