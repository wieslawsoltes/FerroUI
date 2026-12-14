/-!
  # FerroLean.Src.Dock.FerroDockFerro.Mdi
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Mdi

-- 12. src/Dock/FerroDock.Ferro (`classic_mdi_layout_manager.rs:L218-289`)
def clampMdiAxis (pos size avail : Int) : Int × Int :=
  let w := max 0 (min size avail)
  let x0 := max 0 pos
  let x := if x0 + w > avail then max 0 (avail - w) else x0
  (x, w)

theorem dock_ferro_mdi_clamp_contained (pos size avail : Int) (hav : 0 ≤ avail) :
    let (x, w) := clampMdiAxis pos size avail
    0 ≤ x ∧ 0 ≤ w ∧ w ≤ avail ∧ x + w ≤ avail := by
  unfold clampMdiAxis
  dsimp only
  split <;> omega

end FerroLean.Src.Dock.FerroDockFerro.Mdi
