/-!
  # FerroLean.Bindings.Avalonia.WindowPlatforms

  A window of .NET can have a platform there, which FerroUI asks for the cursor, the decorations, the insets and the input pane
  (`native/src/members_windows.rs`). The window has it, and it has the window weakly.

  * The first platform of a window stays: a second one is not taken.
  * What the platform tells of its insets or its input pane reaches who hears it where the platform has said that it has them, and nobody else.
  * Nothing of it holds the window.
-/

namespace FerroLean.Bindings.Avalonia.WindowPlatforms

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

end FerroLean.Bindings.Avalonia.WindowPlatforms
