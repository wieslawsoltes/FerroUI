/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Resources
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Resources

def classifyBom (bs : List Nat) : Nat × Bool × Nat :=
  match bs with
  | 0xFF :: 0xFE :: 0 :: 0 :: _ => (4, false, 4)
  | 0 :: 0 :: 0xFE :: 0xFF :: _ => (4, true, 4)
  | 0xFF :: 0xFE :: _ => (2, false, 2)
  | 0xFE :: 0xFF :: _ => (2, true, 2)
  | 0xEF :: 0xBB :: 0xBF :: _ => (1, false, 3)
  | _ => (1, false, 0)

theorem embedded_resources_bom_skip_in_bounds_and_utf32_priority (bs : List Nat) :
    (classifyBom bs).2.2 ≤ bs.length ∧
    classifyBom (0xFF :: 0xFE :: 0 :: 0 :: bs) = (4, false, 4) := by
  refine ⟨?_, rfl⟩
  unfold classifyBom
  split <;> simp

end FerroLean.Components.FerroBoard.FerroBoardCore.Resources
