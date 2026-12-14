/-!
  # FerroLean.Src.FerroUIControls.RichText
-/

namespace FerroLean.Src.FerroUIControls.RichText

def replaceRangeEnd (s e prevLen valLen : Nat) : Nat :=
  if s == e then s else e - prevLen + valLen

theorem rich_edit_replace_end_preserves_order_and_delta (s e prevLen valLen : Nat)
    (h : s + prevLen ≤ e) :
    replaceRangeEnd s s prevLen valLen = s ∧
    s ≤ replaceRangeEnd s e prevLen valLen := by
  unfold replaceRangeEnd
  refine ⟨by simp, ?_⟩
  split <;> omega

end FerroLean.Src.FerroUIControls.RichText
