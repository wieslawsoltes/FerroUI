/-!
  # FerroLean.Src.FerroUIEditCore.UnicodeCase
-/

namespace FerroLean.Src.FerroUIEditCore.UnicodeCase

def applyDelta (lo hi stride cp : Nat) (delta : Int) : Nat :=
  if lo ≤ cp && cp ≤ hi && (cp - lo) % stride == 0 then ((cp : Int) + delta).toNat else cp

theorem unicode_case_strided_ascii_and_latin_ext_involution (cp : Nat)
    (hascii : 0x61 ≤ cp ∧ cp ≤ 0x7a) :
    applyDelta 0x41 0x5a 1 (applyDelta 0x61 0x7a 1 cp (-32)) 32 = cp := by
  unfold applyDelta
  simp only [Nat.mod_one, beq_self_eq_true, Bool.and_true]
  have h1 : (decide (0x61 ≤ cp) && decide (cp ≤ 0x7a)) = true := by
    simp only [Bool.and_eq_true, decide_eq_true_eq]; exact hascii
  simp only [h1, ↓reduceIte]
  have h2 : (decide (0x41 ≤ ((cp : Int) + -32).toNat) && decide (((cp : Int) + -32).toNat ≤ 0x5a)) = true := by
    simp only [Bool.and_eq_true, decide_eq_true_eq]; omega
  simp only [h2, ↓reduceIte]
  omega

end FerroLean.Src.FerroUIEditCore.UnicodeCase
