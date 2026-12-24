/-!
  # FerroLean.Src.FerroUISplat.ModeDetection
-/

namespace FerroLean.Src.FerroUISplat.ModeDetection

structure SplatMode where
  inTest : Bool
  deriving DecidableEq

def modeRun : SplatMode := ⟨false⟩
def modeTest : SplatMode := ⟨true⟩

theorem splat_mode_run_test_dichotomy_injective (a b : SplatMode) :
    modeRun ≠ modeTest ∧
    (some a.inTest = some b.inTest → a = b) := by
  refine ⟨by decide, ?_⟩
  cases a; cases b; simp

end FerroLean.Src.FerroUISplat.ModeDetection
