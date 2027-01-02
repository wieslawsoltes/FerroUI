/-!
  # FerroUI.OpenXml.Math: the mathematical alphabets

  The table `ALPHABETS` of `alphabet.rs`, and the numbers of Greek letters.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlMath.Alphabets

def latin : List Nat := [0x1D400, 0x1D434, 0x1D468, 0x1D49C, 0x1D4D0, 0x1D504, 0x1D56C, 0x1D538, 0x1D5A0,
  0x1D5D4, 0x1D608, 0x1D63C, 0x1D670]
def greek : List Nat := [0x1D6A8, 0x1D6E2, 0x1D71C, 0x1D756, 0x1D790]
def digits : List Nat := [0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6]

/-- Every block of letters, with its first one and how many it has. -/
def blocks : List (Nat × Nat) := latin.map (·, 52) ++ greek.map (·, 58) ++ digits.map (·, 10)

def apart (one other : Nat × Nat) : Bool := one.1 + one.2 ≤ other.1 || other.1 + other.2 ≤ one.1

theorem blocks_are_apart : ∀ one ∈ blocks, ∀ other ∈ blocks, one = other ∨ apart one other = true := by
  decide

/-- `alphabet.rs`: no character is in two blocks, so a styled letter says which alphabet it is of, and
    which letter: `plain` finds what `styled` was given. -/
theorem math_letters_are_in_one_alphabet (one other : Nat × Nat) (h_one : one ∈ blocks) (h_other : other ∈ blocks)
    (i j : Nat) (h_i : i < one.2) (h_j : j < other.2) (h : one.1 + i = other.1 + j) : one = other ∧ i = j := by
  have h_same : one = other := by
    rcases blocks_are_apart one h_one other h_other with h_same | h_apart
    · exact h_same
    · simp only [apart, Bool.or_eq_true, decide_eq_true_eq] at h_apart
      omega
  exact ⟨h_same, by subst h_same; omega⟩

/-- `alphabet.rs`: the letters are all in the part of Unicode where `plain` looks for them. -/
theorem math_letters_are_in_their_range :
    ∀ block ∈ blocks, 0x1D400 ≤ block.1 ∧ block.1 + block.2 ≤ 0x1D800 := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlMath.Alphabets
