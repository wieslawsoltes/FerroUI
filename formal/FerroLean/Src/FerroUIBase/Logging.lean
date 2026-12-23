/-!
  # FerroLean.Src.FerroUIBase.Logging
-/

namespace FerroLean.Src.FerroUIBase.Logging

def sinkEnabled (minLevel level : Nat) (areaOk : Bool) : Bool :=
  decide (minLevel ≤ level) && areaOk

theorem string_log_sink_severity_monotone_and_fatal_enabled (minL l1 l2 : Nat) (areaOk : Bool)
    (hmin : minL ≤ 5) (hle : l1 ≤ l2) :
    (sinkEnabled minL l1 areaOk = true → sinkEnabled minL l2 areaOk = true) ∧
    (areaOk = true → sinkEnabled minL 5 areaOk = true) := by
  unfold sinkEnabled
  constructor
  · simp only [Bool.and_eq_true, decide_eq_true_eq]; rintro ⟨h1, h2⟩; exact ⟨by omega, h2⟩
  · intro ha; simp only [ha, Bool.and_true, decide_eq_true_eq]; exact hmin

end FerroLean.Src.FerroUIBase.Logging
