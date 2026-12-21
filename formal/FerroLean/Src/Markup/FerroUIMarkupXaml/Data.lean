/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Data
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Data

def shouldRepublish (evSeq lookedUpAt : Nat) : Bool := decide (lookedUpAt < evSeq)

theorem dynamic_resource_seq_gate_rejects_stale_and_dup (evSeq looked : Nat) :
    shouldRepublish looked looked = false ∧
    (evSeq ≤ looked → shouldRepublish evSeq looked = false) ∧
    (shouldRepublish evSeq looked = true → looked < evSeq) := by
  unfold shouldRepublish
  refine ⟨by simp, fun h => decide_eq_false (by omega), fun h => of_decide_eq_true h⟩

end FerroLean.Src.Markup.FerroUIMarkupXaml.Data
