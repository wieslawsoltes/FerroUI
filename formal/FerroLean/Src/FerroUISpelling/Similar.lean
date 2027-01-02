/-!
  # FerroUI.Spelling: words that look alike

  The model of the limit in `Dictionary::similar` in `similar.rs`. `clamp` of Rust panics when the
  least value is larger than the greatest one.
-/

namespace FerroLean.Src.FerroUISpelling.Similar

def leastWrong : Nat := 1
def mostWrong (letters : Nat) : Nat := (letters + 1) / 2

/-- How many letters of a word may be wrong, with `factor` twentieths of them allowed. -/
def wrong (letters factor : Nat) : Nat := min (max (letters * factor / 20) leastWrong) (mostWrong letters)

/-- `similar.rs`: for a word that is not empty the limits are in order, one letter may always be
    wrong, and never more than half of them, rounded up. -/
theorem spelling_wrong_letters_are_limited (letters factor : Nat) (h : 0 < letters) :
    leastWrong ≤ mostWrong letters ∧ 1 ≤ wrong letters factor ∧ 2 * wrong letters factor ≤ letters + 1 := by
  simp only [wrong, leastWrong, mostWrong]
  omega

end FerroLean.Src.FerroUISpelling.Similar
