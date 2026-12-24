/-!
  # FerroLean.Src.FerroUIHotReload.Root
-/

namespace FerroLean.Src.FerroUIHotReload.Root

/-- `HotReload` fail-closed coverage guard: if `!allAffectedCovered`, revision is unchanged and no target commits. -/
def hotReloadApply (appliedRev : Nat) (allCovered commitOk : Bool) : Nat × Bool :=
  if !allCovered then (appliedRev, false)
  else if commitOk then (appliedRev + 1, true)
  else (appliedRev, false)

theorem hotreload_fail_closed_preserves_revision (rev : Nat) (commitOk : Bool) :
    hotReloadApply rev false commitOk = (rev, false) := rfl

end FerroLean.Src.FerroUIHotReload.Root
