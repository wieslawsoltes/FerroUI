/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Screen
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Screen

structure SubAcct where
  sub : Option Nat
  created : Nat
  disposed : Nat

def SubAcct.wf (s : SubAcct) : Prop :=
  s.created = s.disposed + (if s.sub.isSome then 1 else 0)

def SubAcct.subscribe (s : SubAcct) (target : Option Nat) : SubAcct :=
  if s.sub = target then s
  else
    let d := s.disposed + (if s.sub.isSome then 1 else 0)
    let c := s.created + (if target.isSome then 1 else 0)
    ⟨target, c, d⟩

theorem screens_changed_single_subscription_conservation (s : SubAcct) (t : Option Nat)
    (hwf : s.wf) :
    (s.subscribe t).wf ∧ (s.subscribe t).sub = t ∧ s.subscribe s.sub = s := by
  unfold SubAcct.wf SubAcct.subscribe at *
  refine ⟨?_, ?_, by simp⟩
  · by_cases heq : s.sub = t
    · simp [heq, hwf]
    · simp only [heq, ↓reduceIte]; omega
  · by_cases heq : s.sub = t <;> simp [heq]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Screen
