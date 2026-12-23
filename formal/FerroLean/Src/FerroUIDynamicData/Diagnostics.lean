/-!
  # FerroLean.Src.FerroUIDynamicData.Diagnostics
-/

namespace FerroLean.Src.FerroUIDynamicData.Diagnostics

def nextSummaryIdx : Option Nat → Nat
  | none => 0
  | some k => k + 1

theorem change_summary_next_index_and_overall_monotonicity (k ovA latA ovR latR : Nat) :
    nextSummaryIdx none = 0 ∧
    nextSummaryIdx (some k) = k + 1 ∧
    ovA ≤ ovA + latA ∧ ovR ≤ ovR + latR := by
  simp [nextSummaryIdx]

end FerroLean.Src.FerroUIDynamicData.Diagnostics
