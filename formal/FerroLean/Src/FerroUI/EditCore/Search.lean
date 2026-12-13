/-!
  # FerroLean.Src.FerroUI.EditCore.Search
-/

namespace FerroLean.EditCore.Search

theorem regex_search_utf16_overflow_free_range_equiv (offset length units : Nat) :
    (¬ (offset > units ∨ length > units - offset)) ↔ offset + length ≤ units := by
  omega

end FerroLean.EditCore.Search
