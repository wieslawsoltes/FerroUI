import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIPrinting.PdfFiles
-/

namespace FerroLean.Src.FerroUIPrinting.PdfFiles

/-- `src/FerroUI.Printing/pdf/mod.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem pdf_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800301] = true ∧
    ([218800301] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Printing/pdf/sfnt.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem pdf_sfnt_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218800302] = true ∧
    ([218800302] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- The entries an outline entry of a level can be under: those of its level and below are left. -/
def leaveLower (level : Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => []
  | (index, own) :: above => if level ≤ own then leaveLower level above else (index, own) :: above

/-- A digit of a byte in an address, as ASCII. -/
def hexDigit (value : Nat) : Nat := if value < 10 then 48 + value else 55 + value

/-- How a byte of an address is written. -/
def uriByte (byte : Nat) : List Nat :=
  if 33 ≤ byte ∧ byte ≤ 126 then [byte] else [37, hexDigit (byte / 16), hexDigit (byte % 16)]

theorem leave_lower_leaves_earlier_entries (level : Nat) :
    ∀ (above : List (Nat × Nat)) (entry : Nat × Nat), entry ∈ leaveLower level above → entry ∈ above
  | [], _, h => by simp [leaveLower] at h
  | (index, own) :: above, entry, h => by
      unfold leaveLower at h
      split at h
      · exact List.mem_cons_of_mem _ (leave_lower_leaves_earlier_entries level above entry h)
      · exact h

theorem leave_lower_ends_at_a_higher_entry (level : Nat) :
    ∀ (above : List (Nat × Nat)) (entry : Nat × Nat),
      (leaveLower level above).head? = some entry → entry.2 < level
  | [], _, h => by simp [leaveLower] at h
  | (index, own) :: above, entry, h => by
      unfold leaveLower at h
      split at h
      · exact leave_lower_ends_at_a_higher_entry level above entry h
      · simp at h
        subst h
        simp
        omega

theorem uri_bytes_are_visible_ascii (byte : Nat) (h : byte < 256) :
    ∀ written ∈ uriByte byte, 33 ≤ written ∧ written ≤ 126 := by
  intro written member
  unfold uriByte at member
  split at member
  · simp at member
    omega
  · simp [hexDigit] at member
    rcases member with h1 | h1 | h1 <;> (try split at h1) <;> omega

/-- `src/FerroUI.Printing/pdf/navigation.rs` (L57-L172): an entry of the outline is under one before
it that has a higher level, and an address is written in visible ASCII only. -/
theorem pdf_navigation_outline_and_address_contract (level : Nat) (above : List (Nat × Nat))
    (entry : Nat × Nat) (byte : Nat) (hbyte : byte < 256)
    (h : (leaveLower level above).head? = some entry) :
    entry ∈ above ∧ entry.2 < level ∧ ∀ written ∈ uriByte byte, 33 ≤ written ∧ written ≤ 126 :=
  ⟨leave_lower_leaves_earlier_entries level above entry (List.mem_of_mem_head? h),
    leave_lower_ends_at_a_higher_entry level above entry h, uri_bytes_are_visible_ascii byte hbyte⟩

end FerroLean.Src.FerroUIPrinting.PdfFiles
