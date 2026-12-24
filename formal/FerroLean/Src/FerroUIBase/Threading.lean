/-!
  # FerroLean.Src.FerroUIBase.Threading
-/

namespace FerroLean.Src.FerroUIBase.Threading

/-- `DispatcherPriorityQueue` 17-chain priority mapping (`[-7..9]` -> `[0..16]`). -/
def dispatcherChainIndex (prio : Int) : Nat := (prio + 7).toNat

theorem base_dispatcher_priority_monotone (p1 p2 : Int) (h1 : -7 ≤ p1) (h2 : p1 < p2) :
    dispatcherChainIndex p1 < dispatcherChainIndex p2 := by
  unfold dispatcherChainIndex
  omega

end FerroLean.Src.FerroUIBase.Threading
