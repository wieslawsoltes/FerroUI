import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.Src.Vello.FerroUIVello.Root
-/

namespace FerroLean.Src.Vello.FerroUIVello.Root
open FerroLean.Core.Models.HitTestAndPointer

/-- Power-of-2 reduction `reduction_for(d)`: smallest `2^k ≥ 1` with `d ≤ 4 * 2^k` (bounded fuel). -/
def reductionForAux (fuel d r : Nat) : Nat :=
  match fuel with
  | 0 => r
  | fuel' + 1 => if d ≤ 4 * r then r else reductionForAux fuel' d (r * 2)

def reductionFor (d : Nat) : Nat := reductionForAux 16 d 1

theorem vello_reduction_for_pos (d : Nat) : reductionFor d ≥ 1 := by
  unfold reductionFor
  suffices ∀ f r, r ≥ 1 → reductionForAux f d r ≥ 1 from this 16 1 (by omega)
  intro f
  induction f with
  | zero => intro r hr; simpa [reductionForAux] using hr
  | succ f' ih =>
    intro r hr
    simp only [reductionForAux]
    split
    · exact hr
    · exact ih (r * 2) (by omega)

theorem vello_reduction_for_satisfies_bound (d : Nat) (hd : d ≤ 4 * 65536) :
    d ≤ 4 * reductionFor d := by
  unfold reductionFor
  suffices ∀ f r, d ≤ 4 * (r * 2 ^ f) → d ≤ 4 * reductionForAux f d r from
    this 16 1 (by simpa using hd)
  intro f
  induction f with
  | zero => intro r hr; simpa [reductionForAux] using hr
  | succ f' ih =>
    intro r hr
    simp only [reductionForAux]
    split
    · assumption
    · apply ih (r * 2)
      have hpow : r * 2 ^ (f' + 1) = r * 2 * 2 ^ f' := by
        rw [Nat.pow_succ, Nat.mul_comm (2 ^ f') 2, ← Nat.mul_assoc]
      rw [← hpow]; exact hr

end FerroLean.Src.Vello.FerroUIVello.Root
