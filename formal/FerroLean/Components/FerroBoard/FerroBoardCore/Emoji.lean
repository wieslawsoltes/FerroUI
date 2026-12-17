/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Emoji
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Emoji

def addEmoji (maxRec e : Nat) (xs : List Nat) : List Nat :=
  (e :: xs.filter (fun x => decide (x ≠ e))).take maxRec

def toneOf (cp : Nat) : Nat := cp - 0x1F3FB + 1

theorem emoji_history_mru_cap_and_fitzpatrick_bijection (m e : Nat) (xs : List Nat) :
    (addEmoji m e xs).length ≤ m ∧
    (0 < m → (addEmoji m e xs).head? = some e) ∧
    ([0x1F3FB, 0x1F3FC, 0x1F3FD, 0x1F3FE, 0x1F3FF].map toneOf = [1, 2, 3, 4, 5]) := by
  refine ⟨List.length_take_le _ _, ?_, by decide⟩
  intro hm
  cases m with
  | zero => omega
  | succ k => simp [addEmoji]

end FerroLean.Components.FerroBoard.FerroBoardCore.Emoji
