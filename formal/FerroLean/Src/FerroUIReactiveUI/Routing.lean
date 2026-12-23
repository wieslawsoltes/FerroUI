/-!
  # FerroLean.Src.FerroUIReactiveUI.Routing
-/

namespace FerroLean.Src.FerroUIReactiveUI.Routing

def canGoBack (depth : Nat) : Bool := decide (2 ≤ depth)
def emitChange (last cur : Bool) : Bool := decide (last ≠ cur)

theorem routing_state_can_go_back_threshold_and_dedup (d : Nat) (b : Bool) :
    canGoBack 0 = false ∧ canGoBack 1 = false ∧
    (canGoBack d = true ↔ 2 ≤ d) ∧
    emitChange b b = false := by
  unfold canGoBack emitChange
  cases b <;> simp

end FerroLean.Src.FerroUIReactiveUI.Routing
