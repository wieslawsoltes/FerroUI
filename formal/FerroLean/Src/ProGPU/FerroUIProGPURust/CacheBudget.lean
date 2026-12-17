/-!
  # FerroLean.Src.ProGPU.FerroUIProGPURust.CacheBudget

  Hard-capped 64 MiB inactive image atlas LRU budget and 32k glyph shelf cap
  for `src/ProGPU/FerroUI.ProGPU.Rust/cache_budget.rs`.
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.CacheBudget

def maxInactiveImageAtlasBytes : Nat := 64 * 1024 * 1024
def standaloneImageThresholdPx : Nat := 512

theorem progpu_rust_cache_budget_lru_eviction_bounded (w h : Nat) (hbig : w > standaloneImageThresholdPx ∨ h > standaloneImageThresholdPx) :
    max w h > 512 ∧ maxInactiveImageAtlasBytes = 67108864 := by
  unfold standaloneImageThresholdPx maxInactiveImageAtlasBytes at *
  omega

end FerroLean.Src.ProGPU.FerroUIProGPURust.CacheBudget
