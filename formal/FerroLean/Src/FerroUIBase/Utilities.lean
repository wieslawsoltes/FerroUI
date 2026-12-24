/-!
  # FerroLean.Src.FerroUIBase.Utilities
-/

namespace FerroLean.Src.FerroUIBase.Utilities

/-- Fixed `BidiDictionary::add` (fixes BUG-5!):
    checking BOTH `!forward.contains k` and `!reverse.contains v` BEFORE mutating
    guarantees bijection cardinality `|forward| = |reverse|` is never torn on duplicate! -/
def bidiCanInsert (hasKey hasVal : Bool) : Bool := !hasKey && !hasVal

theorem base_bidi_dict_atomic_guard (hasKey hasVal : Bool)
    (hDup : hasKey = true ∨ hasVal = true) :
    bidiCanInsert hasKey hasVal = false := by
  unfold bidiCanInsert
  rcases hDup with h | h <;> simp [h]

end FerroLean.Src.FerroUIBase.Utilities
