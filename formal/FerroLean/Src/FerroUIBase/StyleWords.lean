/-!
  # FerroLean.Src.FerroUIBase.StyleWords

  Two words of the style engine.

  * `src/FerroUI.Base/styling/engine/names.rs`: a class a compiled selector names has a number; the first 128 numbers are
    bits of a mask (`bit`), the others have none and are kept as a list. Two classes with bits never share one, so a mask
    says exactly which of them an element has.
  * `src/FerroUI.Base/property_store/side_cell.rs`: the word of a store is null, the address of the rare part, the address
    of a state marked by its lowest bit, or that of what a template gives, marked by the next one. The addresses are
    multiples of four, so the word always says which of the four it is.
-/

namespace FerroLean.Src.FerroUIBase.StyleWords

/-- The bit of a class: `1 << class` below the width of the mask, none above. -/
def bit (width c : Nat) : Nat := if c < width then 2 ^ c else 0

/-- A class below the width has a bit. -/
theorem a_class_below_the_width_has_a_bit (width c : Nat) (h : c < width) : bit width c ≠ 0 := by
  simp [bit, h]

/-- Two classes below the width have the same bit only if they are the same class. -/
theorem two_classes_never_share_a_bit (width a b : Nat) (ha : a < width) (hb : b < width) (same : bit width a = bit width b) :
    a = b := by
  simp only [bit, ha, hb, ite_true] at same
  rcases Nat.lt_trichotomy a b with lt | eq | gt
  · have := Nat.pow_lt_pow_right (show 1 < 2 by decide) lt
    omega
  · exact eq
  · have := Nat.pow_lt_pow_right (show 1 < 2 by decide) gt
    omega

/-- A class above the width has no bit: it is kept as a list. -/
theorem a_class_above_the_width_is_in_the_list (width c : Nat) (h : width ≤ c) : bit width c = 0 := by
  simp [bit, Nat.not_lt.mpr h]

/-- What the word of a store holds. -/
inductive Word where
  | nothing
  | rare (address : Nat)
  | state (address : Nat)
  | template (address : Nat)
  deriving DecidableEq

/-- The word as it is written: a state is marked by its lowest bit, what a template gives by the next one. -/
def encode : Word → Nat
  | .nothing => 0
  | .rare a => a
  | .state a => a + 1
  | .template a => a + 2

/-- The word as it is read (`get`, `is_state`, `is_template`). -/
def decode (n : Nat) : Word :=
  if n = 0 then .nothing
  else if n % 2 = 1 then .state (n - 1)
  else if n % 4 = 2 then .template (n - 2)
  else .rare n

/-- Addresses are multiples of four and not null. -/
def Aligned (a : Nat) : Prop := a % 4 = 0 ∧ a ≠ 0

/-- The word always says what it holds. -/
theorem the_word_says_what_it_holds (w : Word) (h : ∀ a, (w = .rare a ∨ w = .state a ∨ w = .template a) → Aligned a) :
    decode (encode w) = w := by
  cases w with
  | nothing => simp [encode, decode]
  | rare a =>
    have ⟨even, nonzero⟩ := h a (Or.inl rfl)
    have first : ¬ a % 2 = 1 := by omega
    simp [encode, decode, nonzero, first, even]
  | state a =>
    have ⟨even, _⟩ := h a (Or.inr (Or.inl rfl))
    have odd : (a + 1) % 2 = 1 := by omega
    simp [encode, decode, odd]
  | template a =>
    have ⟨even, _⟩ := h a (Or.inr (Or.inr rfl))
    have first : ¬ (a + 2) % 2 = 1 := by omega
    have second : (a + 2) % 4 = 2 := by omega
    simp only [encode, decode, ite_eq_right first, ite_eq_left second]
    simp

end FerroLean.Src.FerroUIBase.StyleWords
