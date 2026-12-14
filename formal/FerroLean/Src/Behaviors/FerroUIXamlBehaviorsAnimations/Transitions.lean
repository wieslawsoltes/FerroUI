/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Transitions
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Transitions

def addTrans (st : Option (List Nat)) (t : Nat) : Option (List Nat) :=
  some (st.getD [] ++ [t])

def clearTrans (st : Option (List Nat)) : Bool × Option (List Nat) :=
  match st with | none => (false, none) | some _ => (true, some [])

def replaceTrans (st newSt : Option (List Nat)) : Option (List Nat) × Option (List Nat) :=
  (newSt, st)

theorem transition_operations_add_clear_and_replace_roundtrip
    (st newSt : Option (List Nat)) (t : Nat) :
    (addTrans st t).getD [] = st.getD [] ++ [t] ∧
    clearTrans none = (false, none) ∧
    (let (cur, old) := replaceTrans st newSt; (replaceTrans cur old).1 = st) := by
  cases st <;> simp [addTrans, clearTrans, replaceTrans]

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Transitions
