/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Themes
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Themes

def upsertLen (curLen : Nat) (existing : Option Nat) : Nat × Nat :=
  match existing with
  | some i => (i, curLen)
  | none => (curLen, curLen + 1)

theorem keyboard_theme_registry_upsert_preserves_index_bounds (n : Nat) (ex : Option Nat)
    (h : ∀ i, ex = some i → i < n) :
    let (idx, n') := upsertLen n ex
    idx < n' ∧ n ≤ n' := by
  cases ex with
  | none => simp [upsertLen]
  | some i =>
    have hi := h i rfl
    simp [upsertLen, hi]

end FerroLean.Components.FerroBoard.FerroBoardControls.Themes
