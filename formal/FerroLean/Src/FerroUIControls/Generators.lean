/-!
  # FerroLean.Src.FerroUIControls.Generators
-/

namespace FerroLean.Src.FerroUIControls.Generators

def recycleKeyAt (k : Nat) : Nat := 2 ^ 63 + k

theorem recycle_key_unique_ids_ge_2pow63_injective (i j : Nat) (h : i < j) :
    2 ^ 63 ≤ recycleKeyAt i ∧ recycleKeyAt i < recycleKeyAt j := by
  unfold recycleKeyAt
  omega

end FerroLean.Src.FerroUIControls.Generators
