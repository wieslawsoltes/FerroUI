/-!
  # FerroLean.Src.FerroUIControls.BreadcrumbBar
-/

namespace FerroLean.Src.FerroUIControls.BreadcrumbBar

theorem breadcrumb_ellipsis_focus_jump_roundtrip (firstShown : Nat) (_h : 1 < firstShown) :
    let nextFrom0 := 0 + firstShown
    let prevFromFirst := nextFrom0 - firstShown
    nextFrom0 = firstShown ∧ prevFromFirst = 0 := by
  dsimp
  omega

end FerroLean.Src.FerroUIControls.BreadcrumbBar
