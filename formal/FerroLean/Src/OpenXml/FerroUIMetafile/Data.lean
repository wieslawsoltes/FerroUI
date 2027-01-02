/-!
  # FerroUI.Metafile: reading data

  The model of `Bytes` in `bytes.rs`, and of the length of a row of a bitmap in `bitmap.rs`.
-/

namespace FerroLean.Src.OpenXml.FerroUIMetafile.Data

structure Bytes where
  length : Nat
  position : Nat

/-- `Bytes::take`, with the lengths alone: nothing when there are not so many bytes. -/
def Bytes.take (bytes : Bytes) (count : Nat) : Option Bytes :=
  if count ≤ bytes.length - bytes.position then some ⟨bytes.length, bytes.position + count⟩ else none

/-- `bytes.rs`: reading stays inside of the data, however large a length in a file is. -/
theorem metafile_reading_stays_inside (bytes after : Bytes) (count : Nat) (h : bytes.position ≤ bytes.length)
    (h_read : bytes.take count = some after) :
    after.position ≤ after.length ∧ after.length = bytes.length ∧ after.position = bytes.position + count := by
  simp only [Bytes.take] at h_read
  split at h_read
  · cases h_read
    exact ⟨by show bytes.position + count ≤ bytes.length; omega, rfl, rfl⟩
  · cases h_read

/-- `bytes.rs`: two reads are the same as one of both lengths. -/
theorem metafile_reads_add_up (bytes : Bytes) (a b : Nat) (h : bytes.position ≤ bytes.length) :
    (bytes.take a).bind (fun after => after.take b) = bytes.take (a + b) := by
  simp only [Bytes.take]
  by_cases h_a : a ≤ bytes.length - bytes.position
  · simp only [h_a, ↓reduceIte, Option.bind_some]
    by_cases h_b : a + b ≤ bytes.length - bytes.position
    · rw [ite_eq_left h_b, ite_eq_left (by omega), Nat.add_assoc]
    · rw [ite_eq_right h_b, ite_eq_right (by omega)]
  · rw [ite_eq_right h_a, ite_eq_right (by omega)]
    rfl

/-- `rows`: the bytes of a row, which ends at a multiple of four. -/
def stride (width depth : Nat) : Nat := (width * depth + 31) / 32 * 4

/-- `bitmap.rs`: a row has room for its pixels, ends at a multiple of four bytes, and is not longer
    than it has to be. -/
theorem metafile_bitmap_row_length (width depth : Nat) :
    width * depth ≤ stride width depth * 8 ∧ stride width depth % 4 = 0 ∧
    stride width depth * 8 < width * depth + 32 := by
  simp only [stride]
  generalize width * depth = bits
  omega

end FerroLean.Src.OpenXml.FerroUIMetafile.Data
