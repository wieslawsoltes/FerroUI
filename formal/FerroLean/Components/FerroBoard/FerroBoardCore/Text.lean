/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Text
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Text

def decodeSurr (hi lo : Nat) : Nat :=
  0x10000 + (hi - 0xD800) * 1024 + (lo - 0xDC00)

theorem utf16_surrogate_pair_decode_range_and_injective (h1 l1 h2 l2 : Nat)
    (hh1 : 0xD800 ≤ h1 ∧ h1 ≤ 0xDBFF) (hl1 : 0xDC00 ≤ l1 ∧ l1 ≤ 0xDFFF)
    (hh2 : 0xD800 ≤ h2 ∧ h2 ≤ 0xDBFF) (hl2 : 0xDC00 ≤ l2 ∧ l2 ≤ 0xDFFF) :
    0x10000 ≤ decodeSurr h1 l1 ∧ decodeSurr h1 l1 ≤ 0x10FFFF ∧
    (decodeSurr h1 l1 = decodeSurr h2 l2 → h1 = h2 ∧ l1 = l2) := by
  unfold decodeSurr
  omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Text
