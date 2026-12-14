/-!
  # FerroLean.Src.FerroUIDynamicData.Cache
-/

namespace FerroLean.Src.FerroUIDynamicData.Cache

/-- `SourceCache` delta count update: Add (+1), Remove (-1), Update/Refresh/Moved (0). -/
inductive CacheReason | add | update | remove | refresh | moved deriving DecidableEq, Repr

def cacheCountDelta : CacheReason → Int
  | .add => 1
  | .remove => -1
  | .update | .refresh | .moved => 0

theorem dd_cache_update_refresh_preserve_count (n : Int) :
    n + cacheCountDelta .update = n ∧
    n + cacheCountDelta .refresh = n ∧
    n + cacheCountDelta .moved = n := by
  simp [cacheCountDelta]

/-- Fixed `IndexCalculator::get_insert_position_binary` (fixes BUG-3!):
    handling `index ≥ 0` (NOT `index > 0`) guarantees `insertPos ≤ listLen` even when `index = 0`! -/
def ddBinaryInsertPos (rawIndex listLen : Int) : Nat :=
  if rawIndex ≥ 0 then min rawIndex.toNat listLen.toNat
  else min ((-rawIndex - 1).toNat) listLen.toNat

theorem dd_binary_insert_pos_bounded (rawIndex listLen : Int) :
    ddBinaryInsertPos rawIndex listLen ≤ listLen.toNat := by
  unfold ddBinaryInsertPos
  split <;> omega

end FerroLean.Src.FerroUIDynamicData.Cache
