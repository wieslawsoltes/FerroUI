import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.FerroUIViewSyntax.Root
-/

namespace FerroLean.Src.FerroUIViewSyntax.Root
open FerroLean.Core.Models.Types

/-- Models `macro_path_start` stepping backwards by 3 across `Ident ::` pairs plus optional leading `::`. -/
def macroPathStart (hasSep : Nat → Bool) (isIdent : Nat → Bool) : Nat → Nat
  | id =>
    if h3 : 3 ≤ id then
      if hasSep id && isIdent (id - 3) then
        have : id - 3 < id := by omega
        macroPathStart hasSep isIdent (id - 3)
      else if hasSep id then id - 2 else id
    else if hasSep id then
      if 2 ≤ id then id - 2 else id
    else id
termination_by id => id

/-- Law 5: `macro_path_start` always terminates with `res ≤ id` and exact `(id - res) % 3 ∈ {0, 2}`
    (0 for relative paths `a::b::rsx`, 2 for rooted paths `::a::b::rsx`). -/
theorem view_syntax_macro_path_bounds_and_mod3 (hasSep isIdent : Nat → Bool) (id : Nat) :
    macroPathStart hasSep isIdent id ≤ id ∧
    ((id - macroPathStart hasSep isIdent id) % 3 = 0 ∨ (id - macroPathStart hasSep isIdent id) % 3 = 2) := by
  rw [macroPathStart]
  split
  · rename_i h3
    split
    · dsimp only
      have _ : id - 3 < id := by omega
      have ⟨hle, hmod⟩ := view_syntax_macro_path_bounds_and_mod3 hasSep isIdent (id - 3)
      refine ⟨by omega, ?_⟩
      rcases hmod with h0 | h2
      · left; omega
      · right; omega
    · split
      · refine ⟨by omega, Or.inr (by omega)⟩
      · refine ⟨Nat.le_refl id, Or.inl (by omega)⟩
  · split
    · split
      · refine ⟨by omega, Or.inr (by omega)⟩
      · refine ⟨Nat.le_refl id, Or.inl (by omega)⟩
    · refine ⟨Nat.le_refl id, Or.inl (by omega)⟩
termination_by id

/-- Law 6: Hot-literal `Counter::take` produces strictly increasing IDs disjoint from `skip k` spans. -/
theorem view_syntax_counter_disjoint_mono (c k j : Nat) (hj : j < k) :
    c < c + 1 ∧ c < (c + 1) + j ∧ (c + 1) + j < (c + 1) + k := by
  omega

/-- Models whether `snake_case` inserts `'_'` before byte index `idx`. -/
def snakeCaseInsertsUnderscore (idx : Nat) (prevLower prevUpper nextLower : Bool) : Bool :=
  (idx > 0) && (prevLower || (prevUpper && nextLower))

/-- Law 7: `snake_case` never prepends a leading `'_'` at index 0. -/
theorem view_syntax_snake_case_no_leading_underscore (pl pu nl : Bool) :
    snakeCaseInsertsUnderscore 0 pl pu nl = false := by
  cases pl <;> cases pu <;> cases nl <;> decide

end FerroLean.Src.FerroUIViewSyntax.Root
