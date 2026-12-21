/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonPlatform.Root
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonPlatform.Root

/-- Deterministic collation comparison on normalized Nat keys (`search_collation.rs`). -/
def compareNormKey (a b : Nat) : Int :=
  if a < b then -1 else if a == b then 0 else 1

theorem ribbon_collation_order_laws (a b : Nat) :
    compareNormKey a a = 0 ∧
    compareNormKey a b = -compareNormKey b a := by
  unfold compareNormKey
  constructor
  · simp
  · by_cases h1 : a < b
    · have h2 : ¬(b < a) := by omega
      have h3 : (b == a) = false := by simp; omega
      simp [h1, h2, h3]
    · by_cases h2 : a = b
      · subst h2; simp
      · have h3 : b < a := by omega
        have h4 : (a == b) = false := by simp [h2]
        simp [h1, h3, h4]

end FerroLean.Components.FerroRibbon.FerroRibbonPlatform.Root
