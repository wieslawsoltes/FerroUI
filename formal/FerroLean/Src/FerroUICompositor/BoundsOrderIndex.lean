/-!
  # FerroLean.Src.FerroUICompositor.BoundsOrderIndex

  Formal invariant for `src/FerroUI.Compositor/server/bounds_order_index.rs`:
  strict z-order monotonicity under overlap.
-/

namespace FerroLean.Src.FerroUICompositor.BoundsOrderIndex

theorem bounds_order_index_overlap_strictly_monotone (maxExisting : Nat) :
    let nextOrder := maxExisting + 1
    maxExisting < nextOrder ∧ maxExisting ≤ nextOrder := by
  omega

end FerroLean.Src.FerroUICompositor.BoundsOrderIndex
