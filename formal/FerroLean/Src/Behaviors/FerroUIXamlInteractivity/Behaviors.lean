/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Behaviors
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Behaviors

def resolveParam (cmdParam : Option Nat) (hasConv passEv : Bool) (ev : Nat) : Option Nat :=
  match cmdParam with
  | some p => some p
  | none => if hasConv || passEv then some ev else none

def paramKnown (cmdParam : Option Nat) (hasConv passEv : Bool) : Bool :=
  cmdParam.isSome || (!hasConv && !passEv)

theorem invoke_command_known_parameter_independent_of_event
    (cmdParam : Option Nat) (hasConv passEv : Bool) (e1 e2 : Nat)
    (hk : paramKnown cmdParam hasConv passEv = true) :
    resolveParam cmdParam hasConv passEv e1 = cmdParam ∧
    resolveParam cmdParam hasConv passEv e1 = resolveParam cmdParam hasConv passEv e2 := by
  cases cmdParam with
  | some p => simp [resolveParam]
  | none =>
    cases hasConv <;> cases passEv <;> simp [paramKnown, resolveParam] at hk ⊢

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Behaviors
