/-!
  # FerroLean.Src.Windows.FerroUIWin32.Input
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Input

def nativeScopes (names : List Nat) (fallback : Nat) (isPriv : Bool) : List Nat :=
  let base := if names.isEmpty then [fallback] else names
  if isPriv then base ++ [61] else base

theorem imm32_native_scopes_nonempty_and_private_flag_sound
    (names : List Nat) (fallback : Nat) (isPriv : Bool) :
    0 < (nativeScopes names fallback isPriv).length ∧
    (isPriv = true → 61 ∈ nativeScopes names fallback isPriv) := by
  unfold nativeScopes
  cases names <;> cases isPriv <;> simp

end FerroLean.Src.Windows.FerroUIWin32.Input
