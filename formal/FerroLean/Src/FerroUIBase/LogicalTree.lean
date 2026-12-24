/-!
  # FerroLean.Src.FerroUIBase.LogicalTree
-/

namespace FerroLean.Src.FerroUIBase.LogicalTree

def isLogicalAncestor (selfId : Nat) (targetAncestors : Option (List Nat)) : Bool :=
  match targetAncestors with
  | none => false
  | some ancs => ancs.contains selfId

theorem logical_ancestors_self_head_and_none_false (selfId : Nat) (ancs : List Nat) :
    isLogicalAncestor selfId none = false ∧
    (selfId :: ancs).head? = some selfId ∧
    (selfId :: ancs).length = ancs.length + 1 := by
  simp [isLogicalAncestor]

end FerroLean.Src.FerroUIBase.LogicalTree
