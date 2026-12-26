import FerroLean.Src.FerroUIWindowingContracts.PlatformPickers

/-!
  # src/FerroUI.Controls.ColorPicker :: `color_view/color_view.rs` (#1852)

  A `ColorView` in the flyout of a button (and the flyout of a `ColorPicker`) is registered as a
  drawn picker of the kind `Color`; the color picker of the platform is shown with the color and
  the alpha setting of the view, and its `completed` sets the color only while the view lives and
  only for a picked color: a dismissed picker leaves the color as it was.
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorViewPicker

open FerroLean.Src.FerroUIWindowingContracts.PlatformPickers

/-- An ARGB color. -/
abbrev Argb := Nat × Nat × Nat × Nat

/-- The kind `static_constructor` registers `ColorView` with. -/
def registeredKind : PickerKind := .color

/-- What `show_platform_picker` asks the platform for: the color shown first and whether the
    user can change its alpha. -/
def request (color : Argb) (alphaEnabled : Bool) : Argb × Bool := (color, alphaEnabled)

/-- The `completed` of the request: the color of the view after the picker closed (`none` for a
    view that no longer lives). -/
def completed (view : Option Argb) (picked : Option Argb) : Option Argb :=
  match view, picked with
  | some _, some c => some c
  | v, none => v
  | none, _ => none

/-- `color_view.rs` (L202-L221): the view is a drawn color picker (kind value 2); the platform
    shows its color and alpha setting; a picked color becomes the color of a living view, and a
    dismissal or a view already gone changes nothing. -/
theorem color_view_platform_pick (c p : Argb) (a : Bool) :
    registeredKind.code = 2 ∧ request c a = (c, a) ∧
    completed (some c) (some p) = some p ∧ completed (some c) none = some c ∧
    completed none (some p) = none ∧
    (∀ v, completed v none = v) := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, ?_⟩
  intro v; cases v <;> rfl

end FerroLean.Src.FerroUIControlsColorPicker.ColorViewPicker
