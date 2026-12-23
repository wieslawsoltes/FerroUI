/-!
  # FerroLean.Src.FerroUISystem.Threading
-/

namespace FerroLean.Src.FerroUISystem.Threading

structure CancelInner where
  canceled : Bool
  entries : List Nat
  deriving DecidableEq

def cancelStep (s : CancelInner) : Bool × CancelInner :=
  if s.canceled then (false, s) else (true, ⟨true, []⟩)

theorem cancellation_token_none_and_irreversible_cancel (s : CancelInner) :
    (cancelStep s).2.canceled = true ∧
    (cancelStep (cancelStep s).2).1 = false ∧
    (cancelStep ⟨false, s.entries⟩).2.entries = [] := by
  cases s with | mk c e => cases c <;> simp [cancelStep]

end FerroLean.Src.FerroUISystem.Threading
