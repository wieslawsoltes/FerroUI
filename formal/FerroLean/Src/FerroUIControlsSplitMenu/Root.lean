/-!
  # FerroLean.Src.FerroUIControlsSplitMenu.Root
-/

namespace FerroLean.Src.FerroUIControlsSplitMenu.Root

-- 19. src/FerroUI.Controls.SplitMenu (`split_menu_flyout_item.rs:L23-28`)
def splitMenuSubmenuWidth : Int := 40

def isOnPrimaryPart (x y w h : Int) : Bool :=
  decide (0 ≤ x) && decide (0 ≤ y) && decide (y ≤ h) && decide (x < w - splitMenuSubmenuWidth)

theorem controls_splitmenu_narrow_never_hits_primary (x y w h : Int) (hnarrow : w ≤ 40) :
    isOnPrimaryPart x y w h = false := by
  unfold isOnPrimaryPart splitMenuSubmenuWidth
  simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]
  omega

end FerroLean.Src.FerroUIControlsSplitMenu.Root
