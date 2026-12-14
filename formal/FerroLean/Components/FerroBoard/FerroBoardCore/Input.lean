/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Input
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Input

structure PtrSlots where
  active : Nat
  free : Nat
  total : Nat
  ver : Nat

def PtrSlots.insertNew (s : PtrSlots) : PtrSlots :=
  if 0 < s.free then ⟨s.active + 1, s.free - 1, s.total, s.ver + 1⟩
  else ⟨s.active + 1, 0, s.total + 1, s.ver + 1⟩

def PtrSlots.removeOne (s : PtrSlots) : PtrSlots :=
  if 0 < s.active then ⟨s.active - 1, s.free + 1, s.total, s.ver⟩ else s

theorem pointer_map_slot_freelist_conservation (s : PtrSlots) (h : s.active + s.free = s.total) :
    s.insertNew.active + s.insertNew.free = s.insertNew.total ∧
    s.ver < s.insertNew.ver ∧
    s.removeOne.active + s.removeOne.free = s.removeOne.total := by
  unfold PtrSlots.insertNew PtrSlots.removeOne
  refine ⟨?_, ?_, ?_⟩
  · by_cases hf : 0 < s.free <;> simp [hf] <;> omega
  · by_cases hf : 0 < s.free <;> simp [hf] <;> omega
  · by_cases ha : 0 < s.active <;> simp [ha] <;> omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Input
