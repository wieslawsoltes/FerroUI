/-!
  # FerroLean.Src.FerroUI.Base.Diagnostics
-/

namespace FerroLean.Base.Diagnostics

theorem perf_counters_since_plus_monoid_laws (a b : Nat) (hle : a ≤ b) :
    (a + b) - b = a ∧ a - a = 0 ∧ (b - a) + a = b := by
  omega

end FerroLean.Base.Diagnostics
