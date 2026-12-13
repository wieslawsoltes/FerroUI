/-!
  # FerroLean.Src.FerroUI.BuildTasksTypeSystem
-/

namespace FerroLean.BuildTasks.TypeSystem

def isAssignable (pos : Nat) (otherChain : List Nat) : Bool := otherChain.contains pos

theorem model_class_assignable_reflexive_on_self_chain (pos : Nat) (rest : List Nat) :
    isAssignable pos (pos :: rest) = true := by
  simp [isAssignable]

end FerroLean.BuildTasks.TypeSystem
