/-!
  # FerroLean.Src.FerroUIThemesMaterial.Root
-/

namespace FerroLean.Src.FerroUIThemesMaterial.Root

/-- `Material` `SheetState` anchor ordering (`0 ≤ expanded ≤ partial ≤ hidden = viewport`). -/
def materialSheetAnchors (viewport sheet : Nat) : Nat × Nat × Nat :=
  let hidden   := viewport
  let expanded := viewport - min viewport sheet
  let partial_ := max expanded (viewport / 2)
  (expanded, min partial_ hidden, hidden)

theorem themes_material_sheet_anchors_ordered (viewport sheet : Nat) :
    let (exp, part, hid) := materialSheetAnchors viewport sheet
    exp ≤ part ∧ part ≤ hid ∧ hid = viewport := by
  unfold materialSheetAnchors
  omega

end FerroLean.Src.FerroUIThemesMaterial.Root
