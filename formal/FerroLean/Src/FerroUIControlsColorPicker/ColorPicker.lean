/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorPicker
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorPicker

structure PickerSlots where
  content : Nat
  tmpl : Nat
  hAlign : Nat
  vAlign : Nat
  deriving DecidableEq

theorem color_picker_four_content_slots_noninterference (s : PickerSlots) (v : Nat) :
    ({ s with content := v }).content = v ∧
    ({ s with content := v }).tmpl = s.tmpl ∧
    ({ s with content := v }).hAlign = s.hAlign ∧
    ({ s with content := v }).vAlign = s.vAlign := by
  cases s; simp

/-- Exact `#[repr(i32)]` model of `ColorPickerDisplayMode` (`DropDown = 0`, `Inline = 1`). -/
inductive ColorPickerDisplayMode where
  | dropDown
  | inline
  deriving DecidableEq

def ColorPickerDisplayMode.toRepr : ColorPickerDisplayMode → Nat
  | .dropDown => 0
  | .inline => 1

def ColorPickerDisplayMode.fromRepr? : Nat → Option ColorPickerDisplayMode
  | 0 => some .dropDown
  | 1 => some .inline
  | _ => none

/-- `ColorPickerDisplayMode` has default `DropDown = 0`, injective `i32` discriminants,
    exact `fromRepr? ∘ toRepr = some`, and rejects out-of-range discriminants (`>= 2`). -/
theorem color_picker_display_mode_repr_bijection (m : ColorPickerDisplayMode) (n : Nat) :
    ColorPickerDisplayMode.dropDown.toRepr = 0 ∧
    ColorPickerDisplayMode.inline.toRepr = 1 ∧
    ColorPickerDisplayMode.fromRepr? m.toRepr = some m ∧
    (2 ≤ n → ColorPickerDisplayMode.fromRepr? n = none) := by
  refine ⟨rfl, rfl, ?_, ?_⟩
  · cases m <;> rfl
  · intro hn
    match n, hn with
    | 0, h => omega
    | 1, h => omega
    | _ + 2, _ => rfl

end FerroLean.Src.FerroUIControlsColorPicker.ColorPicker
