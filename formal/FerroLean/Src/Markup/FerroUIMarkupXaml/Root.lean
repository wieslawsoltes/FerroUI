/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Root
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Root

def popStackIdx (idx : Nat) : Option Nat :=
  if idx > 0 then some (idx - 1) else none

theorem eager_parent_stack_enumerator_in_bounds_and_exhausts (idx len : Nat) (hle : idx ≤ len) :
    popStackIdx 0 = none ∧
    ∀ next, popStackIdx idx = some next → next < len ∧ next < idx := by
  unfold popStackIdx
  refine ⟨by simp, ?_⟩
  intro next h
  split at h
  · cases h; omega
  · cases h

end FerroLean.Src.Markup.FerroUIMarkupXaml.Root
