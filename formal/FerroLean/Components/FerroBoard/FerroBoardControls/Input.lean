/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Input
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Input

def clampRange (start len curLen : Nat) : Nat × Nat :=
  let s := min start curLen
  let l := min len (curLen - s)
  (s, l)

theorem text_box_input_replace_clamp_and_max_length_bound
    (start len curLen maxLen insLen : Nat) (hcur : curLen ≤ maxLen) :
    let (s, l) := clampRange start len curLen
    let avail := maxLen - (curLen - l)
    let inserted := min insLen avail
    s + l ≤ curLen ∧ (curLen - l) + inserted ≤ maxLen := by
  dsimp only [clampRange]
  omega

end FerroLean.Components.FerroBoard.FerroBoardControls.Input
