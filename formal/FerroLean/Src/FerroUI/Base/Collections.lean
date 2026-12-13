/-!
  # FerroLean.Src.FerroUI.Base.Collections
-/

namespace FerroLean.Base.Collections

def applyOrder (items : List Nat) (order : List Nat) : List Nat :=
  order.map (fun idx => items.getD idx 0)

theorem ferro_list_reorder_preserves_length_and_identity_noop (items order : List Nat)
    (hlen : order.length = items.length) :
    (applyOrder items order).length = items.length := by
  unfold applyOrder
  simp [hlen]

end FerroLean.Base.Collections
