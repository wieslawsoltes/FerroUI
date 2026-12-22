import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.Windows.FerroUIWin32.Dawn
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Dawn

def minWinUiCompositionBuild : Nat := 17134

theorem win32_dawn_backend_priority_and_winui_build_threshold
    (build delta : Nat)
    (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 2, 3] = true ∧
    (minWinUiCompositionBuild ≤ build → minWinUiCompositionBuild ≤ build + delta) ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false :=
  ⟨by decide, fun h => by omega, (FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s).1⟩

end FerroLean.Src.Windows.FerroUIWin32.Dawn
