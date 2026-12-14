/-!
  # FerroLean.Src.FerroUISplat.Logging
-/

namespace FerroLean.Src.FerroUISplat.Logging

def mruInsert (maxCap k : Nat) (entries : List Nat) : List Nat :=
  (k :: entries.filter (fun x => decide (x ≠ k))).take maxCap

theorem splat_mru_cache_eviction_preserves_capacity_bound (maxCap k : Nat) (entries : List Nat) :
    (mruInsert maxCap k entries).length ≤ maxCap := by
  unfold mruInsert
  exact List.length_take_le _ _

end FerroLean.Src.FerroUISplat.Logging
