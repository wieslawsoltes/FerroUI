/-!
  # FerroLean.Src.FerroUIDynamicData.Internal
-/

namespace FerroLean.Src.FerroUIDynamicData.Internal

structure DelivQueue where
  terminated : Bool
  items : List Nat
  deriving DecidableEq

def DelivQueue.terminate (_q : DelivQueue) : DelivQueue := ⟨true, []⟩
def DelivQueue.enqueue (q : DelivQueue) (x : Nat) : DelivQueue :=
  if q.terminated then q else ⟨false, q.items ++ [x]⟩

theorem delivery_queue_terminal_absorption_invariant (q : DelivQueue) (x : Nat) :
    q.terminate.terminated = true ∧
    q.terminate.items = [] ∧
    (q.terminate.enqueue x) = q.terminate := by
  simp [DelivQueue.terminate, DelivQueue.enqueue]

end FerroLean.Src.FerroUIDynamicData.Internal
