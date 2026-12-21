/-!
  # FerroLean.Src.FerroUIDesignerLanguage.Formatting
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.Formatting

def openOff (cur : Option Nat) (pos : Nat) : Option Nat :=
  match cur with | some s => some s | none => some pos

def closeOn (cur : Option Nat) (endPos : Nat) : Option (Nat × Nat) × Option Nat :=
  match cur with | some s => (some (s, endPos), none) | none => (none, none)

theorem formatter_disabled_ranges_well_formed_nested_off (s1 s2 e : Nat) (hle : s1 ≤ e) :
    openOff (openOff none s1) s2 = some s1 ∧
    closeOn none e = (none, none) ∧
    (let (sp, st) := closeOn (some s1) e; sp = some (s1, e) ∧ st = none ∧ s1 ≤ e) := by
  simp [openOff, closeOn, hle]

end FerroLean.Src.FerroUIDesignerLanguage.Formatting
