/-!
  # FerroLean.Src.FerroUISystem.RootPart02
-/

namespace FerroLean.Src.FerroUISystem.RootPart02

def xmlWithin (depth limit : Nat) : List Bool → Bool
  | [] => true
  | isOpen :: tl =>
    let d' := if isOpen then depth + 1 else depth - 1
    decide (d' ≤ limit) && xmlWithin d' limit tl

theorem xml_nesting_limit_monotonicity_and_saturating_close
    (ops : List Bool) (d l1 l2 : Nat) (hl : l1 ≤ l2) :
    xmlWithin d l1 ops = true → xmlWithin d l2 ops = true := by
  induction ops generalizing d with
  | nil => intro _; rfl
  | cons b tl ih =>
    unfold xmlWithin
    simp only [Bool.and_eq_true, decide_eq_true_eq]
    rintro ⟨h1, h2⟩
    exact ⟨Nat.le_trans h1 hl, ih _ h2⟩

end FerroLean.Src.FerroUISystem.RootPart02
