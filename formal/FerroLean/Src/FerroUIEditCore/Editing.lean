/-!
  # FerroLean.Src.FerroUIEditCore.Editing
-/

namespace FerroLean.Src.FerroUIEditCore.Editing

theorem selection_segment_ordered_length_and_contains_ends (anchor caret : Nat) :
    let s := min anchor caret
    let e := max anchor caret
    s ≤ e ∧ s + (e - s) = e ∧ (s ≤ anchor ∧ anchor ≤ e) ∧ (s ≤ caret ∧ caret ≤ e) := by
  dsimp
  omega

end FerroLean.Src.FerroUIEditCore.Editing
