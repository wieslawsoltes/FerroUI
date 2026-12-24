/-!
  # FerroLean.Src.FerroUIControls.Automation
-/

namespace FerroLean.Src.FerroUIControls.Automation

theorem text_span_rebase_preserves_length_and_weight_bounds
    (reqS reqE runS runE w : Nat) (h1 : reqS ≤ runS) (h2 : runS < runE) (h3 : runE ≤ reqE) :
    let ns := runS - reqS
    let ne := runE - reqS
    ns < ne ∧ ne ≤ reqE - reqS ∧ ne - ns = runE - runS ∧
    1 ≤ min 1000 (max 1 w) ∧ min 1000 (max 1 w) ≤ 1000 := by
  dsimp
  omega

/-- Pure model of `content_display_name` (#2214): a visual-tree control (`isControl = true`)
    never exposes its Rust/CLR class name as an accessible name, while non-visual content
    (strings, numbers, view models) keeps its formatted display string. -/
def contentDisplayName (isControl : Bool) (display : String) : Option String :=
  if isControl then none else some display

theorem content_display_name_suppresses_visual_controls (isControl : Bool) (display : String) :
    (isControl = true → contentDisplayName isControl display = none) ∧
    (isControl = false → contentDisplayName isControl display = some display) := by
  cases isControl <;> simp [contentDisplayName]

end FerroLean.Src.FerroUIControls.Automation
