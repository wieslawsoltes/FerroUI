/-!
  # FerroUI.VisualBasic.Project: the copies of compressed streams

  The model of `distance_bits` and of the 16 bits of a copy in `compress.rs`.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicProject.Compression

/-- The power of two that is not below a number. -/
def powerAbove (number : Nat) : Nat := if number ≤ 1 then 0 else (number - 1).log2 + 1

/-- `distance_bits` -/
def distanceBits (before : Nat) : Nat := min (max (powerAbove before) 4) 12

theorem number_is_below_its_power (number : Nat) : number ≤ 2 ^ powerAbove number := by
  by_cases h : number ≤ 1
  · simp [powerAbove, h]
  · have h_log : number - 1 < 2 ^ ((number - 1).log2 + 1) := Nat.lt_log2_self
    simp only [powerAbove, h, ↓reduceIte]
    omega

/-- `distance_bits`: every distance back to what is there already has room in its bits. -/
theorem basic_copy_distance_has_room (before distance : Nat) (h_before : before ≤ 4096)
    (h : 1 ≤ distance ∧ distance ≤ before) : distance - 1 < 2 ^ distanceBits before := by
  have h_power := number_is_below_its_power before
  by_cases h_small : powerAbove before ≤ 12
  · have h_bits : powerAbove before ≤ distanceBits before := by simp only [distanceBits]; omega
    have h_pow : 2 ^ powerAbove before ≤ 2 ^ distanceBits before := Nat.pow_le_pow_right (by decide) h_bits
    omega
  · have h_bits : distanceBits before = 12 := by simp only [distanceBits]; omega
    rw [h_bits]
    have h_value : (2 : Nat) ^ 12 = 4096 := by decide
    omega

/-- The 16 bits of a copy, with `bits` of them for the length. -/
def copyOf (distance length bits : Nat) : Nat := (distance - 1) * 2 ^ bits + (length - 3)

/-- `compress_chunk`, `decompress`: a copy is read back with the distance and the length that it was
    written with. -/
theorem basic_copy_comes_back (distance length bits : Nat) (h_distance : 1 ≤ distance) (h_length : 3 ≤ length)
    (h_most : length ≤ 2 ^ bits + 2) :
    copyOf distance length bits / 2 ^ bits + 1 = distance ∧ copyOf distance length bits % 2 ^ bits + 3 = length := by
  have h_pos : 0 < 2 ^ bits := Nat.two_pow_pos bits
  have h_small : length - 3 < 2 ^ bits := by omega
  simp only [copyOf]
  rw [Nat.mul_comm, Nat.mul_add_div h_pos, Nat.mul_add_mod, Nat.div_eq_of_lt h_small, Nat.mod_eq_of_lt h_small]
  omega

end FerroLean.Src.VisualBasic.FerroUIVisualBasicProject.Compression
