import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.Markup.FerroUIMarkup.RootPart01
-/

namespace FerroLean.Src.Markup.FerroUIMarkup.RootPart01
open FerroLean.Core.Models.Types

/-- Exact ZigZag bijection `Int32 ≃ UInt32` (`compiled_operands.rs`):
    `enc(v) = 2*v` if `v ≥ 0`, else `-2*v - 1`; `dec(u) = u/2` if even, else `-(u/2) - 1`. -/
def zigzagEncode : Int → Nat
  | Int.ofNat n   => 2 * n
  | Int.negSucc n => 2 * n + 1

def zigzagDecode (u : Nat) : Int :=
  if u % 2 == 0 then Int.ofNat (u / 2) else Int.negSucc (u / 2)

theorem markup_zigzag_roundtrip_int (v : Int) :
    zigzagDecode (zigzagEncode v) = v := by
  cases v with
  | ofNat n =>
      unfold zigzagEncode zigzagDecode
      have hmod : (2 * n) % 2 = 0 := by omega
      have hdiv : (2 * n) / 2 = n := by omega
      simp [hmod, hdiv]
  | negSucc n =>
      unfold zigzagEncode zigzagDecode
      have hne : (2 * n + 1) % 2 ≠ 0 := by omega
      have hmod : ((2 * n + 1) % 2 == 0) = false := beq_false_of_ne hne
      have hdiv : (2 * n + 1) / 2 = n := by omega
      simp [hmod, hdiv]

theorem markup_zigzag_roundtrip_nat (u : Nat) :
    zigzagEncode (zigzagDecode u) = u := by
  unfold zigzagDecode
  by_cases hev : u % 2 = 0
  · simp only [hev, beq_self_eq_true, ↓reduceIte, zigzagEncode]
    omega
  · have hmod : (u % 2 == 0) = false := beq_false_of_ne hev
    simp only [hmod, Bool.false_eq_true, ↓reduceIte, zigzagEncode]
    omega

/-- Compact `f64` integer tag (`compiled_operands.rs`):
    integers `k ∈ [-32, 222]` map bijectively to `0..=254`; tag `255` escapes to full 8-byte IEEE-754. -/
def compactF64Tag (k : Int) : Nat :=
  if -32 ≤ k ∧ k ≤ 222 then (k + 32).toNat else 255

theorem markup_compact_f64_tag_bijection (k : Int) (hLo : -32 ≤ k) (hHi : k ≤ 222) :
    compactF64Tag k < 255 ∧ (compactF64Tag k : Int) - 32 = k := by
  unfold compactF64Tag
  have hCond : -32 ≤ k ∧ k ≤ 222 := ⟨hLo, hHi⟩
  simp [hCond]; omega

/-- Canonical ULEB128 1-to-5 byte decoder rejecting overlong (`shift > 0 ∧ byte = 0`) and overflow (`shift = 28 ∧ byte > 15`). -/
def uleb128Decode : List Nat → Nat → Nat → Option Nat
  | [], _, _ => none
  | b :: rest, shift, acc =>
      if b ≥ 256 then none
      else if shift = 28 ∧ b > 15 then none
      else if b < 128 then
        if shift > 0 ∧ b = 0 then none
        else some (acc + b * 2 ^ shift)
      else
        if shift ≥ 28 then none
        else uleb128Decode rest (shift + 7) (acc + (b - 128) * 2 ^ shift)

theorem markup_uleb128_rejects_noncanonical_and_overflow :
    uleb128Decode [0] 0 0 = some 0 ∧
    uleb128Decode [127] 0 0 = some 127 ∧
    uleb128Decode [128, 1] 0 0 = some 128 ∧
    uleb128Decode [128, 0] 0 0 = none ∧
    uleb128Decode [255, 255, 255, 255, 16] 0 0 = none ∧
    uleb128Decode [255, 255, 255, 255, 15] 0 0 = some 4294967295 := by
  decide

end FerroLean.Src.Markup.FerroUIMarkup.RootPart01
