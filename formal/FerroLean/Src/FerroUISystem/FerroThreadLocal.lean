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

def tlsVecGrowCap (cur needed : Nat) : Nat :=
  if needed ≤ cur then cur else max (max needed (2 * cur)) 4

/-- `src/FerroUI.System/ferro_thread_local/table.rs`: `SystemVec::reserve` grows
    directly via `std::alloc::System` (bypassing `#[global_allocator]`) and always
    satisfies `needed ≤ newCap` and `cur ≤ newCap`. -/
theorem thread_local_system_vec_capacity_bounds (cur needed : Nat) :
    needed ≤ tlsVecGrowCap cur needed ∧ cur ≤ tlsVecGrowCap cur needed := by
  unfold tlsVecGrowCap
  split <;> omega

end FerroLean.Src.FerroUISystem.FerroThreadLocal
