/-!
  # FerroLean.Src.Dock.FerroDockFerro.Diagnostics
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Diagnostics

def raiseSnapshot (subs : List Nat) (payload : Nat) : List (Nat × Nat) :=
  subs.map (fun s => (s, payload))

theorem dock_diagnostic_multicast_snapshot_count_invariant (subs : List Nat) (p : Nat) :
    (raiseSnapshot subs p).length = subs.length ∧
    ∀ pair ∈ raiseSnapshot subs p, pair.2 = p := by
  unfold raiseSnapshot
  refine ⟨List.length_map _ _, ?_⟩
  intro pair h
  rcases List.mem_map.mp h with ⟨_, _, rfl⟩
  rfl

end FerroLean.Src.Dock.FerroDockFerro.Diagnostics
