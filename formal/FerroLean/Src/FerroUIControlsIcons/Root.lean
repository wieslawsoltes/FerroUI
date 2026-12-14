/-!
  # FerroLean.Src.FerroUIControlsIcons.Root
-/

namespace FerroLean.Src.FerroUIControlsIcons.Root

-- 10. src/FerroUI.Controls.Icons (`placement.rs:L13-20`)
def iconPlacementAdmissible (bw bh sw sh : Int) : Bool :=
  decide (0 < bw) && decide (0 < bh) && decide (0 < sw) && decide (0 < sh)

theorem controls_icons_rejects_degenerate_dims (bw bh sw sh : Int) :
    iconPlacementAdmissible bw bh sw sh = true ↔ 0 < bw ∧ 0 < bh ∧ 0 < sw ∧ 0 < sh := by
  unfold iconPlacementAdmissible
  simp [and_assoc]

end FerroLean.Src.FerroUIControlsIcons.Root
