/-!
  # FerroLean.Src.FerroUIControlsContextHelp.Root
-/

namespace FerroLean.Src.FerroUIControlsContextHelp.Root

-- 8. src/FerroUI.Controls.ContextHelp (`help_callout_layout.rs:L172-181`)
def clampCardAxis (x w areaX areaW : Int) : Int :=
  let hi := max areaX (areaX + areaW - w)
  max areaX (min x hi)

theorem controls_context_help_card_contained (x w areaX areaW : Int)
    (_hw : 0 ≤ w) (hfit : w ≤ areaW) :
    areaX ≤ clampCardAxis x w areaX areaW ∧
    clampCardAxis x w areaX areaW + w ≤ areaX + areaW := by
  unfold clampCardAxis
  dsimp only
  omega

end FerroLean.Src.FerroUIControlsContextHelp.Root
