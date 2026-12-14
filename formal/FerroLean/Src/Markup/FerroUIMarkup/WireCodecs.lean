/-!
  # FerroLean.Src.Markup.FerroUIMarkup.WireCodecs

  Formal verification of compiled XAML wire codecs (`src/Markup/FerroUI.Markup/compiled_operands.rs`):
  - Full canonical ULEB128 encoder + decoder **prefix-free round-trip theorem** for all `n < 2^32`
    (`uleb128DecodePrefix (uleb128Encode n ++ rest) 0 0 = some (n, rest)`)
  - Exact 1-to-5 byte length bound (`1 ≤ (uleb128Encode n).length ≤ 5`)
  - Exact integer delta encoding/decoding telescoping theorem (used for `(line, col)` deltas
    in `TypedResourceProgram` and `TypedStyleProgram`)
-/

namespace FerroLean.Src.Markup.FerroUIMarkup.WireCodecs

/-- Canonical ULEB128 encoder for `u32` values (`compiled_operands.rs:4-10`). -/
def uleb128EncodeAux : Nat → Nat → List Nat
  | 0, n => [n % 128]
  | fuel + 1, n =>
    if n < 128 then [n]
    else (128 + n % 128) :: uleb128EncodeAux fuel (n / 128)

def uleb128Encode (n : Nat) : List Nat :=
  uleb128EncodeAux 4 n

/-- Prefix-decoding ULEB128 decoder returning `(value, remainingBytes)`
    (`compiled_operands.rs:32-48`). Rejects overlong and `u32`-overflow encodings. -/
def uleb128DecodePrefix : List Nat → Nat → Nat → Option (Nat × List Nat)
  | [], _, _ => none
  | b :: rest, shift, acc =>
    if b ≥ 256 then none
    else if shift = 28 ∧ b > 15 then none
    else if b < 128 then
      if shift > 0 ∧ b = 0 then none
      else some (acc + b * 2 ^ shift, rest)
    else
      if shift ≥ 28 then none
      else uleb128DecodePrefix rest (shift + 7) (acc + (b - 128) * 2 ^ shift)

private theorem uleb_roundtrip_gen (fuel : Nat) :
    ∀ (shift n acc : Nat) (rest : List Nat),
      shift + 7 * fuel = 28 →
      n < 16 * 128 ^ fuel →
      (shift > 0 → n ≠ 0) →
      uleb128DecodePrefix (uleb128EncodeAux fuel n ++ rest) shift acc =
        some (acc + n * 2 ^ shift, rest) := by
  induction fuel with
  | zero =>
    intro shift n acc rest hsh hbound hnz
    have hs28 : shift = 28 := by omega
    have hlt16 : n < 16 := by simpa using hbound
    have hm : n % 128 = n := Nat.mod_eq_of_lt (by omega)
    have hn0 : n ≠ 0 := hnz (by omega)
    simp only [uleb128EncodeAux, hm, List.cons_append, List.nil_append, uleb128DecodePrefix]
    have h1 : ¬ (n ≥ 256) := by omega
    have h2 : ¬ (shift = 28 ∧ n > 15) := by omega
    have h3 : n < 128 := by omega
    have h4 : ¬ (shift > 0 ∧ n = 0) := by omega
    simp only [h1, h2, h3, h4, ↓reduceIte, List.nil_append]
    rfl
  | succ f ih =>
    intro shift n acc rest hsh hbound hnz
    unfold uleb128EncodeAux
    by_cases hlt : n < 128
    · simp only [hlt, ↓reduceIte, List.cons_append, List.nil_append, uleb128DecodePrefix]
      have h1 : ¬ (n ≥ 256) := by omega
      have h2 : ¬ (shift = 28 ∧ n > 15) := by omega
      have h4 : ¬ (shift > 0 ∧ n = 0) := by
        intro ⟨hp, hz⟩; exact hnz hp hz
      simp only [h1, h2, hlt, h4, ↓reduceIte]
    · simp only [hlt, ↓reduceIte, List.cons_append, uleb128DecodePrefix]
      have h1 : ¬ (128 + n % 128 ≥ 256) := by omega
      have h2 : ¬ (shift = 28 ∧ 128 + n % 128 > 15) := by omega
      have h3 : ¬ (128 + n % 128 < 128) := by omega
      have h4 : ¬ (shift ≥ 28) := by omega
      simp only [h1, h2, h3, h4, ↓reduceIte]
      have hsub : 128 + n % 128 - 128 = n % 128 := by omega
      rw [hsub]
      have hpow : 16 * 128 ^ (f + 1) = (16 * 128 ^ f) * 128 := by
        rw [Nat.pow_succ, Nat.mul_assoc]
      have hq : n / 128 < 16 * 128 ^ f := by
        rw [hpow, Nat.mul_comm] at hbound
        exact Nat.div_lt_of_lt_mul hbound
      have hqnz : shift + 7 > 0 → n / 128 ≠ 0 := by intro _; omega
      have hr := ih (shift + 7) (n / 128) (acc + n % 128 * 2 ^ shift) rest (by omega) hq hqnz
      rw [hr]
      apply congrArg Option.some
      refine Prod.ext ?_ rfl
      have h2s : 2 ^ (shift + 7) = 128 * 2 ^ shift := by
        have h7 : 2 ^ 7 = 128 := by decide
        rw [Nat.pow_add, h7, Nat.mul_comm]
      rw [h2s]
      calc
        acc + n % 128 * 2 ^ shift + n / 128 * (128 * 2 ^ shift)
            = acc + (n % 128 * 2 ^ shift + n / 128 * 128 * 2 ^ shift) := by
                rw [Nat.add_assoc, ← Nat.mul_assoc]
        _ = acc + (n % 128 + n / 128 * 128) * 2 ^ shift := by
                rw [Nat.add_mul]
        _ = acc + n * 2 ^ shift := by
                have hdn : n % 128 + n / 128 * 128 = n := by omega
                rw [hdn]

/-- **Universal Prefix-Free Canonical ULEB128 Round-Trip Theorem**:
    for EVERY `n < 2^32` and ANY trailing byte stream `rest`, encoding `n` and decoding
    recovers `(n, rest)` identically! -/
theorem uleb128_prefix_roundtrip (n : Nat) (h : n < 2 ^ 32) (rest : List Nat) :
    uleb128DecodePrefix (uleb128Encode n ++ rest) 0 0 = some (n, rest) := by
  have hb : n < 16 * 128 ^ 4 := by
    have heq : 16 * 128 ^ 4 = 2 ^ 32 := by decide
    omega
  have hr := uleb_roundtrip_gen 4 0 n 0 rest rfl hb (fun h0 => by omega)
  simpa [uleb128Encode] using hr

/-- Exact 1-to-5 byte length bound for every `u32` encoded by `uleb128Encode`. -/
theorem uleb128_encode_len_bounds (n : Nat) :
    1 ≤ (uleb128Encode n).length ∧ (uleb128Encode n).length ≤ 5 := by
  have haux : ∀ f m, 1 ≤ (uleb128EncodeAux f m).length ∧ (uleb128EncodeAux f m).length ≤ f + 1 := by
    intro f
    induction f with
    | zero => intro m; simp [uleb128EncodeAux]
    | succ k ih =>
      intro m
      unfold uleb128EncodeAux
      split
      · simp
      · have h := ih (m / 128)
        simp; omega
  exact haux 4 n

/-- Delta-coordinate telescoping (`theme_row_program.rs:45-47`, `theme_style_program.rs:32-36`):
    encoding successive integer positions as `x - prev` and decoding via cumulative addition
    recovers the exact sequence for any starting baseline `prev`. -/
def deltaEncode (prev : Int) : List Int → List Int
  | [] => []
  | x :: xs => (x - prev) :: deltaEncode x xs

def deltaDecode (prev : Int) : List Int → List Int
  | [] => []
  | d :: ds =>
    let cur := prev + d
    cur :: deltaDecode cur ds

theorem delta_coordinate_telescoping (prev : Int) (xs : List Int) :
    deltaDecode prev (deltaEncode prev xs) = xs := by
  induction xs generalizing prev with
  | nil => rfl
  | cons x rest ih =>
    simp only [deltaEncode, deltaDecode]
    have hadd : prev + (x - prev) = x := by omega
    rw [hadd, ih x]

end FerroLean.Src.Markup.FerroUIMarkup.WireCodecs
