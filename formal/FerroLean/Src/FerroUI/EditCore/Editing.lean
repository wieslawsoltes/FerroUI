/-!
  # FerroLean.Src.FerroUI.EditCore.Editing
-/

namespace FerroLean.EditCore.Editing

theorem selection_segment_ordered_length_and_contains_ends (anchor caret : Nat) :
    let s := min anchor caret
    let e := max anchor caret
    s ≤ e ∧ s + (e - s) = e ∧ (s ≤ anchor ∧ anchor ≤ e) ∧ (s ≤ caret ∧ caret ≤ e) := by
  dsimp
  omega

end FerroLean.EditCore.Editing
