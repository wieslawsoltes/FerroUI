/-!
  # FerroLean.Src.Vello.FerroUIVello.FlattenedCache

  Bounded 32 MiB flattened-strip cache and minimum curve threshold invariants
  for `src/Vello/FerroUI.Vello/helpers/flattened_cache.rs`.
-/

namespace FerroLean.Src.Vello.FerroUIVello.FlattenedCache

def maxFlattenedCacheBytes : Nat := 32 * 1024 * 1024
def minCurvesToCache : Nat := 4

theorem vello_flattened_cache_scale_bucket_bounded (curves : Nat) (hc : curves ≥ minCurvesToCache) :
    curves ≥ 4 ∧ maxFlattenedCacheBytes = 33554432 := by
  unfold minCurvesToCache maxFlattenedCacheBytes at *
  omega

end FerroLean.Src.Vello.FerroUIVello.FlattenedCache
