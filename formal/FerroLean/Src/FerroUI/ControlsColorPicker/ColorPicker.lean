/-!
  # FerroLean.Src.FerroUI.ControlsColorPicker.ColorPicker
-/

namespace FerroLean.ControlsColorPicker.ColorPicker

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

end FerroLean.ControlsColorPicker.ColorPicker
