/-!
  # FerroLean.Src.FerroUIFreeDesktop.DbusIme
-/

namespace FerroLean.Src.FerroUIFreeDesktop.DbusIme

def ibusModMask : Nat := 0x5c001fff
def ibusBits : List Nat := [0,1,2,3,4,5,6,7,8,9,10,11,12,26,27,28,30]
def ibusUnion : Nat := ibusBits.foldl (fun acc b => acc ||| (1 <<< b)) 0

theorem ibus_modifier_mask_exact_union_and_disjoint_flags :
    ibusUnion = ibusModMask ∧
    (ibusModMask &&& (1 <<< 24)) = 0 ∧
    (ibusModMask &&& (1 <<< 25)) = 0 := by
  decide

end FerroLean.Src.FerroUIFreeDesktop.DbusIme
