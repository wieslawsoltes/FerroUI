/-!
  # FerroLean.Src.FerroUI.CApi.Include
-/

namespace FerroLean.CApi.Include

def capiFlags : List Nat := [1, 2, 4, 8, 16]

theorem capi_property_flags_disjoint_powers_union_31 :
    capiFlags.foldl (· ||| ·) 0 = 31 ∧
    (capiFlags.all fun a => capiFlags.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.CApi.Include
