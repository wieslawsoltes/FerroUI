/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Collections
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Collections

def maxClrCap : Nat := 0x7FFFFFC7

def grownCap (cur req : Nat) : Nat :=
  max (min (if cur = 0 then 4 else 2 * cur) maxClrCap) req

theorem observable_collection_grown_capacity_bounds_and_monotone (cur req : Nat) :
    req ≤ grownCap cur req ∧
    (req ≤ maxClrCap → grownCap cur req ≤ maxClrCap) ∧
    (cur ≤ maxClrCap → cur ≤ grownCap cur req) ∧
    grownCap 0 req = max 4 req := by
  unfold grownCap maxClrCap
  refine ⟨by omega, ?_, ?_, ?_⟩
  · intro h; split <;> omega
  · intro h; split <;> omega
  · simp only [↓reduceIte]
    have hle : min 4 0x7FFFFFC7 = 4 := by decide
    rw [hle]

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Collections
