/-!
  # FerroLean.Src.FerroUI.Edit.Root
-/

namespace FerroLean.DirectToolingText

-- 9. src/FerroUI.Edit (`bracket_balance.rs:L257-320`)
theorem edit_bracket_bitset_slot_in_bounds (id : Nat) (h : id < 256) :
    id / 64 < 4 ∧ id % 64 < 64 := by
  omega

end FerroLean.DirectToolingText
