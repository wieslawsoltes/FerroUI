/-!
  # FerroLean.Src.FerroUI.Splat.Logging
-/

namespace FerroLean.Splat.Logging

def mruInsert (maxCap k : Nat) (entries : List Nat) : List Nat :=
  (k :: entries.filter (fun x => decide (x ≠ k))).take maxCap

theorem splat_mru_cache_eviction_preserves_capacity_bound (maxCap k : Nat) (entries : List Nat) :
    (mruInsert maxCap k entries).length ≤ maxCap := by
  unfold mruInsert
  exact List.length_take_le _ _

end FerroLean.Splat.Logging
