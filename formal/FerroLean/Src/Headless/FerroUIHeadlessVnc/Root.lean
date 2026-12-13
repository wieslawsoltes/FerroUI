/-!
  # FerroLean.Src.Headless.FerroUIHeadlessVnc.Root
-/

namespace FerroLean.HeadlessVnc.Root

def btnUp (prev cur : Bool) : Bool := prev && !cur
def btnDown (prev cur : Bool) : Bool := !prev && cur

theorem vnc_button_edge_partition_and_modifier_shift (prev cur : Bool) :
    !(btnUp prev cur && btnDown prev cur) = true ∧
    btnUp prev prev = false ∧ btnDown prev prev = false ∧
    (([0, 1, 2, 3, 4, 5, 6, 7] : List Nat).all fun b =>
      (((b &&& 7) <<< 4) >>> 4) == b && (((b &&& 7) <<< 4) &&& 15) == 0) = true := by
  cases prev <;> cases cur <;> decide

end FerroLean.HeadlessVnc.Root
