/-!
  # FerroLean.Src.FerroUIEditCore.Folding
-/

namespace FerroLean.Src.FerroUIEditCore.Folding

def foldingValid (start endPos docLen : Nat) : Bool :=
  !(decide (start ≥ endPos) || decide (endPos > docLen))

theorem folding_manager_create_enforces_nonempty_in_bounds (s e len : Nat)
    (h : foldingValid s e len = true) :
    s < e ∧ e ≤ len ∧ 1 ≤ e - s := by
  unfold foldingValid at h
  simp only [Bool.not_eq_true', Bool.or_eq_false_iff, decide_eq_false_iff_not] at h
  omega

end FerroLean.Src.FerroUIEditCore.Folding
