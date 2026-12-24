/-!
  # FerroLean.Src.Windows.FerroUIWinUI.Root
-/

namespace FerroLean.Src.Windows.FerroUIWinUI.Root

def isHighSurrogate (u : Nat) : Bool := 0xD800 ≤ u && u < 0xDC00

def isLowSurrogate (u : Nat) : Bool := 0xDC00 ≤ u && u < 0xE000

def decodeSurrogatePair (hi lo : Nat) : Nat :=
  0x10000 + (hi - 0xD800) * 1024 + (lo - 0xDC00)

theorem winui_surrogate_pair_in_astral_range (hi lo : Nat)
    (hHi : isHighSurrogate hi = true) (hLo : isLowSurrogate lo = true) :
    let cp := decodeSurrogatePair hi lo
    0x10000 ≤ cp ∧ cp ≤ 0x10FFFF := by
  unfold isHighSurrogate isLowSurrogate decodeSurrogatePair at *
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hHi hLo
  omega



/-- Normalizing a directed FerroUI `TextSelection` (where `start > end` is valid for backwards
    selections) into a WinRT `CoreTextRange` (`StartCaretPosition ≤ EndCaretPosition ≤ len`). -/
def normalizeCoreTextRange (startPos endPos textLen : Nat) : Nat × Nat :=
  let s := min startPos textLen
  let e := min endPos textLen
  (min s e, max s e)

theorem core_text_range_always_ordered (startPos endPos textLen : Nat) :
    let (lo, hi) := normalizeCoreTextRange startPos endPos textLen
    lo ≤ hi ∧ hi ≤ textLen := by
  dsimp only [normalizeCoreTextRange]
  omega

end FerroLean.Src.Windows.FerroUIWinUI.Root
