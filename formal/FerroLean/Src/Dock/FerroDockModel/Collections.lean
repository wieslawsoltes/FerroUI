/-!
  # FerroLean.Src.Dock.FerroDockModel.Collections
-/

namespace FerroLean.Src.Dock.FerroDockModel.Collections

def enumVec (xs : List Nat) : List Nat :=
  (List.range xs.length).map (fun i => xs.getD i 0)

theorem readonly_list_handle_identity_equiv_and_enum_len (xs : List Nat) (a b : Nat) :
    (enumVec xs).length = xs.length ∧ (a = b ↔ b = a) := by
  simp [enumVec, eq_comm]

end FerroLean.Src.Dock.FerroDockModel.Collections
