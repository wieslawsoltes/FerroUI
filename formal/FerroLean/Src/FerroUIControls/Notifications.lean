/-!
  # FerroLean.Src.FerroUIControls.Notifications
-/

namespace FerroLean.Src.FerroUIControls.Notifications

def revIdx (n : Nat) (rev : Bool) (i : Nat) : Nat := if rev then n - 1 - i else i

theorem reversible_stack_index_involution_in_bounds (n i : Nat) (rev : Bool) (hi : i < n) :
    revIdx n rev i < n ∧ revIdx n rev (revIdx n rev i) = i := by
  unfold revIdx
  cases rev <;> simp <;> omega

end FerroLean.Src.FerroUIControls.Notifications
