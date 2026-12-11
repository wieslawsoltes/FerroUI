/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Webapp
-/

namespace FerroLean.Browser.Webapp

theorem browser_input_pane_occlusion_bottom_alignment (top bottom visBottom : Int)
    (_htb : top ≤ bottom) (hvb : top ≤ visBottom) (hvb2 : visBottom ≤ bottom) :
    let covered := min (bottom - top) (bottom - visBottom)
    let y := max 0 (visBottom - top)
    0 ≤ covered ∧ covered ≤ bottom - top ∧ 0 ≤ y ∧ y + covered = bottom - top := by
  dsimp only
  omega

end FerroLean.Browser.Webapp
