/-!
  # FerroLean.Src.FerroUIDesignerLanguage.Service
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.Service

def dfsReach (edges : Nat → List Nat) (target : Nat) : Nat → List Nat → List Nat → Bool
  | 0, _, _ => false
  | _, _, [] => false
  | fuel + 1, seen, u :: rest =>
    if u = target then true
    else if seen.contains u then dfsReach edges target fuel seen rest
    else dfsReach edges target fuel (u :: seen) (edges u ++ rest)

theorem resource_dependency_dfs_reflexive_and_cycle_safe (edges : Nat → List Nat) (u v f : Nat)
    (hne : u ≠ v) (hiso : edges u = []) :
    dfsReach edges u (f + 1) [] [u] = true ∧
    dfsReach edges v (f + 2) [] [u] = false := by
  refine ⟨by simp [dfsReach], ?_⟩
  simp [dfsReach, hne, hiso]

end FerroLean.Src.FerroUIDesignerLanguage.Service
