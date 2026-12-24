/-!
  # FerroLean.Src.FerroUIDesignerProject.RustXaml
-/

namespace FerroLean.Src.FerroUIDesignerProject.RustXaml

def admitManifest (depth : Nat) (hasManifest : Bool) (litCount : Nat) : Bool :=
  decide (depth < 96) && !hasManifest && decide (litCount = 0)

theorem concat_path_depth_cap_and_single_leading_manifest (d l : Nat) (m : Bool) :
    (96 ≤ d → admitManifest d m l = false) ∧
    admitManifest d true l = false ∧
    (0 < l → admitManifest d m l = false) ∧
    admitManifest 0 false 0 = true := by
  unfold admitManifest
  refine ⟨fun h => ?_, by simp, fun h => ?_, by decide⟩
  · have : ¬ (d < 96) := by omega
    simp [this]
  · have : ¬ (l = 0) := by omega
    simp [this]

end FerroLean.Src.FerroUIDesignerProject.RustXaml
