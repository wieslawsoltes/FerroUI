/-!
  # FerroLean.Src.FerroUIReactiveUI.Comparers
-/

namespace FerroLean.Src.FerroUIReactiveUI.Comparers

def chainOrd (p c : Ordering) : Ordering :=
  if p ≠ .eq then p else c

theorem chained_comparer_lexicographic_monoid_laws (a b c : Ordering) :
    chainOrd .eq a = a ∧
    chainOrd a .eq = a ∧
    chainOrd (chainOrd a b) c = chainOrd a (chainOrd b c) := by
  cases a <;> cases b <;> cases c <;> decide

end FerroLean.Src.FerroUIReactiveUI.Comparers
