/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Core
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Core

structure CondSt where
  bind : Option Nat
  prop : Option Nat
  bindVal : Option Nat

def CondSt.wf (s : CondSt) : Prop :=
  !(s.bind.isSome && s.prop.isSome) = true ∧ (s.bind.isNone = true → s.bindVal = none)

def CondSt.setBind (s : CondSt) (nb : Option Nat) : CondSt :=
  if nb.isSome && s.prop.isSome then s
  else ⟨nb, s.prop, if nb.isNone then none else s.bindVal⟩

theorem condition_binding_property_mutual_exclusion_invariant (s : CondSt) (nb : Option Nat)
    (hwf : s.wf) : (s.setBind nb).wf := by
  rcases s with ⟨b, p, bv⟩
  cases b <;> cases p <;> cases nb <;> simp [CondSt.wf, CondSt.setBind] at hwf ⊢ <;> exact hwf

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Core
