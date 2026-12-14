/-!
  # FerroLean.Src.FerroUIDesignerLanguage.Root
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.Root

-- 3. src/FerroUI.Designer.Language (`line_index.rs:L48-140`)
def lineIndexRangeValid (startPos endPos docLen : Nat) : Bool :=
  (startPos ≤ endPos) && (endPos ≤ docLen) && (docLen ≤ 16 * 1024 * 1024)

theorem designer_language_range_ordered_and_bounded (s e d : Nat)
    (h : lineIndexRangeValid s e d = true) :
    s ≤ e ∧ e ≤ d ∧ d ≤ 16 * 1024 * 1024 := by
  unfold lineIndexRangeValid at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact ⟨h.1.1, h.1.2, h.2⟩

end FerroLean.Src.FerroUIDesignerLanguage.Root
