/-!
  # FerroLean.Src.FerroUISplat.Builder
-/

namespace FerroLean.Src.FerroUISplat.Builder

def buildOnce (built : Bool) : Bool × Bool :=
  if built then (false, true) else (true, true)

theorem splat_app_builder_oneshot_build_latch :
    buildOnce false = (true, true) ∧ buildOnce true = (false, true) := by
  decide

end FerroLean.Src.FerroUISplat.Builder
