/-!
  # FerroLean.Src.FerroUIDesignerLanguage.Binding
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.Binding

def admitFix (compiled named anchored : Bool) (matchCnt : Nat) : Bool :=
  !((named && anchored) || (!compiled && !anchored && !named)) && decide (matchCnt = 1)

theorem binding_case_mismatch_anchor_gate_and_unique_match (c n a : Bool) (m : Nat) :
    admitFix c true true m = false ∧
    admitFix false false false m = false ∧
    (admitFix c n a m = true → m = 1) := by
  unfold admitFix
  cases c <;> cases n <;> cases a <;> simp

end FerroLean.Src.FerroUIDesignerLanguage.Binding
