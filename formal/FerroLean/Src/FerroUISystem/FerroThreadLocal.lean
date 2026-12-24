/-!
  # FerroLean.Src.FerroUISystem.FerroThreadLocal
-/

namespace FerroLean.Src.FerroUISystem.FerroThreadLocal

inductive TlsState | empty | alive | destroyed deriving DecidableEq
inductive TlsStored | fresh | replaced | refused deriving DecidableEq

def tlsStore : TlsState → TlsStored × TlsState
  | .empty => (.fresh, .alive)
  | .alive => (.replaced, .alive)
  | .destroyed => (.refused, .destroyed)

theorem thread_local_slot_three_state_destroyed_absorbing :
    tlsStore .empty = (.fresh, .alive) ∧
    tlsStore .alive = (.replaced, .alive) ∧
    tlsStore .destroyed = (.refused, .destroyed) := by
  decide

end FerroLean.Src.FerroUISystem.FerroThreadLocal
