/-!
  # FerroLean.Src.FerroUIDynamicData.Root
-/

namespace FerroLean.Src.FerroUIDynamicData.Root

def emitChangeSet (items : List Nat) (completable : Bool) : List (Bool × Nat) × Bool :=
  (items.map (fun x => (true, x)), completable)

theorem enumerable_as_change_set_len_and_completion_flag (items : List Nat) (c : Bool) :
    (emitChangeSet items c).1.length = items.length ∧
    (emitChangeSet items c).2 = c ∧
    (emitChangeSet items false).2 = false := by
  simp [emitChangeSet]

end FerroLean.Src.FerroUIDynamicData.Root
