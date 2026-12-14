/-!
  # FerroLean.Src.Dock.FerroDockFerro.Services
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Services

def pruneKeys (keys dockables : List Nat) (hasOther : Bool) : List Nat :=
  if hasOther then keys else keys.filter (fun k => decide (k ∉ dockables))

theorem dock_factory_prune_removes_exact_intersection (keys dockables : List Nat) (k : Nat) :
    pruneKeys keys dockables true = keys ∧
    (k ∈ pruneKeys keys dockables false ↔ k ∈ keys ∧ k ∉ dockables) := by
  unfold pruneKeys
  refine ⟨rfl, ?_⟩
  simp [List.mem_filter]

end FerroLean.Src.Dock.FerroDockFerro.Services
