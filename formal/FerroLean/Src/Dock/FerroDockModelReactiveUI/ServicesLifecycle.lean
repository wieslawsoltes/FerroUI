/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesLifecycle
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesLifecycle

def cleanupKey (cleaned : List Nat) (k : Nat) : Bool × List Nat :=
  if k ∈ cleaned then (false, cleaned) else (true, k :: cleaned)

theorem dock_window_lifecycle_cleanup_at_most_once_per_key (cleaned : List Nat) (k : Nat) :
    let (_, c1) := cleanupKey cleaned k
    let (ran2, c2) := cleanupKey c1 k
    ran2 = false ∧ c2 = c1 := by
  dsimp only
  unfold cleanupKey
  by_cases h : k ∈ cleaned <;> simp [h]

end FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesLifecycle
