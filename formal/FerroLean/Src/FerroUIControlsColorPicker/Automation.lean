/-!
  # FerroLean.Src.FerroUIControlsColorPicker.Automation
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.Automation

def setPeerColor (cur : Nat) (parsed : Option Nat) : Bool × Nat :=
  match parsed with
  | none => (false, cur)
  | some c => (true, c)

theorem color_spectrum_peer_set_value_atomic_on_parse_fail (cur c : Nat) :
    setPeerColor cur none = (false, cur) ∧
    setPeerColor cur (some c) = (true, c) ∧
    setPeerColor c (some c) = (true, c) := by
  simp [setPeerColor]

end FerroLean.Src.FerroUIControlsColorPicker.Automation
