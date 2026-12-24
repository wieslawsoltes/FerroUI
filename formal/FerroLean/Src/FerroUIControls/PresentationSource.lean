/-!
  # FerroLean.Src.FerroUIControls.PresentationSource
-/

namespace FerroLean.Src.FerroUIControls.PresentationSource

def firstNonZeroRole : List Nat → Option Nat
  | [] => none
  | r :: rest => if r != 0 then some r else firstNonZeroRole rest

theorem chrome_role_chain_returns_first_non_none (r : Nat) (rest : List Nat) :
    firstNonZeroRole (0 :: rest) = firstNonZeroRole rest ∧
    (r ≠ 0 → firstNonZeroRole (r :: rest) = some r) := by
  refine ⟨by simp [firstNonZeroRole], ?_⟩
  intro hne
  have h1 : (r != 0) = true := bne_iff_ne.mpr hne
  simp [firstNonZeroRole, h1]

end FerroLean.Src.FerroUIControls.PresentationSource
