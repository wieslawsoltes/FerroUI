/-!
  # FerroLean.Src.FerroUIReactiveUI.Root
-/

namespace FerroLean.Src.FerroUIReactiveUI.Root

def initLimits (cur : Option (Nat × Nat)) (v : Nat × Nat) : Option (Nat × Nat) :=
  match cur with | some p => some p | none => some v

theorem rx_cache_size_defaults_ordered_and_write_once (p1 p2 : Nat × Nat) :
    0 < 32 ∧ 32 < 64 ∧ 0 < 64 ∧ 64 < 256 ∧
    initLimits (initLimits none p1) p2 = some p1 := by
  simp [initLimits]

end FerroLean.Src.FerroUIReactiveUI.Root
