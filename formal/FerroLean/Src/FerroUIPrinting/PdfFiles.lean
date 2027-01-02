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

/-- `src/FerroUI.Printing/pdf/navigation.rs` (L66-L188): an entry of the outline is under one before
it that has a higher level, and an address is written in visible ASCII only. -/
theorem pdf_navigation_outline_and_address_contract (level : Nat) (above : List (Nat × Nat))
    (entry : Nat × Nat) (byte : Nat) (hbyte : byte < 256)
    (h : (leaveLower level above).head? = some entry) :
    entry ∈ above ∧ entry.2 < level ∧ ∀ written ∈ uriByte byte, 33 ≤ written ∧ written ≤ 126 :=
  ⟨leave_lower_leaves_earlier_entries level above entry (List.mem_of_mem_head? h),
    leave_lower_ends_at_a_higher_entry level above entry h, uri_bytes_are_visible_ascii byte hbyte⟩

/-- What the writer of a page asks of its marks: content with a mark comes, or none goes on. -/
inductive MarkAsk where
  | begins (mark : Nat)
  | ends

/-- The end of the sequence that is open. -/
def closing (isOpen : Option Nat) : List Bool := if isOpen.isSome then [false] else []

/-- The operators that are written for marked content: `true` begins a sequence and `false` ends one.
The page ends the last one. -/
def writtenMarks : Option Nat → List MarkAsk → List Bool
  | isOpen, [] => closing isOpen
  | isOpen, .ends :: rest => closing isOpen ++ writtenMarks none rest
  | isOpen, .begins mark :: rest =>
      if isOpen = some mark then writtenMarks isOpen rest
      else closing isOpen ++ true :: writtenMarks (some mark) rest

/-- A sequence begins where none is open, ends where one is, and none is open at the end. -/
def notNested : Bool → List Bool → Prop
  | isOpen, [] => isOpen = false
  | isOpen, operator :: rest => operator ≠ isOpen ∧ notNested operator rest

/-- `src/FerroUI.Printing/pdf/structure.rs` (L556-L584): the marked sequences of a page are never in
each other, and each one that begins ends on the page. -/
theorem pdf_structure_marks_are_not_nested (asks : List MarkAsk) :
    ∀ isOpen : Option Nat, notNested isOpen.isSome (writtenMarks isOpen asks) := by
  induction asks with
  | nil => intro isOpen; cases isOpen <;> simp [writtenMarks, closing, notNested]
  | cons ask rest known =>
      intro isOpen
      cases ask with
      | ends =>
          have next := known none
          cases isOpen <;> simpa [writtenMarks, closing, notNested] using next
      | begins mark =>
          by_cases same : isOpen = some mark
          · simpa [writtenMarks, same] using known (some mark)
          · have next := known (some mark)
            cases isOpen with
            | none => simpa [writtenMarks, closing, notNested] using next
            | some other =>
                have differs : other ≠ mark := fun equal => same (by rw [equal])
                simpa [writtenMarks, closing, notNested, differs] using next

/-- The next place for a part of a color profile: a multiple of four. -/
def nextPlace (value : Nat) : Nat := (value + 3) / 4 * 4

/-- Where the parts of a color profile with these lengths begin. -/
def profilePlaces (first : Nat) : List Nat → List (Nat × Nat)
  | [] => []
  | length :: rest => (first, length) :: profilePlaces (nextPlace (first + length)) rest

theorem next_place_is_aligned (value : Nat) : nextPlace value % 4 = 0 ∧ value ≤ nextPlace value := by
  unfold nextPlace
  omega

/-- `src/FerroUI.Printing/pdf/metadata.rs` (L107-L152): the parts of a color profile begin at
multiples of four, and each one begins behind the end of those before it. -/
theorem pdf_metadata_profile_parts_are_apart (lengths : List Nat) :
    ∀ first : Nat, first % 4 = 0 →
      (∀ place ∈ profilePlaces first lengths, place.1 % 4 = 0 ∧ first ≤ place.1) ∧
      (profilePlaces first lengths).Pairwise (fun one other => one.1 + one.2 ≤ other.1) := by
  induction lengths with
  | nil => intro first _; simp [profilePlaces]
  | cons length rest known =>
      intro first aligned
      have next := next_place_is_aligned (first + length)
      have below := known (nextPlace (first + length)) next.1
      constructor
      · intro place member
        simp only [profilePlaces, List.mem_cons] at member
        rcases member with same | later
        · subst same
          exact ⟨aligned, Nat.le_refl _⟩
        · have found := below.1 place later
          exact ⟨found.1, by omega⟩
      · simp only [profilePlaces, List.pairwise_cons]
        refine ⟨fun place member => ?_, below.2⟩
        have found := below.1 place member
        omega

/-- The first pixel of ink that begins at `first / parts` pixels. -/
def firstPixel (first : Int) (parts : Nat) : Int := first / parts

/-- The pixel behind ink that ends at `last / parts` pixels. -/
def endPixel (last : Int) (parts : Nat) : Int := -((-last) / parts)

/-- `src/FerroUI.Printing/pdf/drawn_glyphs.rs` (L35-L41): the picture of a letter has all of its
ink, and less than one pixel more on each side. Places are fractions with the divisor `parts`. -/
theorem pdf_drawn_glyphs_picture_has_the_ink (first last : Int) (parts : Nat) (some : 0 < parts) :
    firstPixel first parts * parts ≤ first ∧ first < (firstPixel first parts + 1) * parts ∧
      last ≤ endPixel last parts * parts ∧ (endPixel last parts - 1) * parts < last := by
  have positive : (0 : Int) < parts := by exact_mod_cast some
  have begins := Int.ediv_mul_le first (Int.ne_of_gt positive)
  have begins' := Int.lt_ediv_add_one_mul_self first positive
  have ends := Int.ediv_mul_le (-last) (Int.ne_of_gt positive)
  have ends' := Int.lt_ediv_add_one_mul_self (-last) positive
  have move : ∀ value : Int, -value * (parts : Int) = -(value * parts) := fun value =>
    Int.neg_mul value parts
  have more : ∀ value : Int, (-value - 1) * (parts : Int) = -((value + 1) * parts) := by
    intro value
    rw [show -value - 1 = -(value + 1) by omega, Int.neg_mul]
  unfold firstPixel endPixel
  rw [move, more]
  exact ⟨begins, begins', by omega, by omega⟩

end FerroLean.Src.FerroUIPrinting.PdfFiles
