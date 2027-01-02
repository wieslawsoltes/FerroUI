/-!
  # FerroUI.OpenXml.Encryption: the container of encrypted files

  The model of `CompoundWriter` and `CompoundFile` in `compound.rs`: the tree of the entries of a
  folder, the sectors of a stream, and the chain that is read from the table of sectors.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.CompoundFile

inductive Tree (α : Type) where
  | none
  | node (left : Tree α) (top : α) (right : Tree α)

def Tree.inOrder {α : Type} : Tree α → List α
  | .none => []
  | .node left top right => left.inOrder ++ top :: right.inOrder

def Tree.depth {α : Type} : Tree α → Nat
  | .none => 0
  | .node left _ right => max left.depth right.depth + 1

/-- `CompoundWriter::plant`: the entry in the middle is above the others. -/
def plant {α : Type} (entries : List α) : Tree α :=
  match h : entries[entries.length / 2]? with
  | none => .none
  | some top =>
    have h_lt : entries.length / 2 < entries.length := (List.getElem?_eq_some_iff.mp h).1
    .node (plant (entries.take (entries.length / 2))) top (plant (entries.drop (entries.length / 2 + 1)))
termination_by entries.length
decreasing_by
  · simp; omega
  · simp; omega

/-- `compound.rs`: the tree has all entries in their order, so they are found by going left or right. -/
theorem compound_tree_keeps_the_order {α : Type} (entries : List α) : (plant entries).inOrder = entries := by
  fun_induction plant entries with
  | case1 entries h =>
    have h_len := List.getElem?_eq_none_iff.mp h
    have h_nil : entries.length = 0 := by omega
    simp [Tree.inOrder, List.length_eq_zero_iff.mp h_nil]
  | case2 entries top h h_lt ih_left ih_right =>
    obtain ⟨h_lt, h_top⟩ := List.getElem?_eq_some_iff.mp h
    simp only [Tree.inOrder, ih_left, ih_right, ← h_top]
    rw [← List.drop_eq_getElem_cons h_lt, List.take_append_drop]

/-- `compound.rs`: a tree of fewer than `2 ^ depth` entries is at most `depth` deep. -/
theorem compound_tree_is_balanced {α : Type} (entries : List α) (depth : Nat) (h_few : entries.length < 2 ^ depth) :
    (plant entries).depth ≤ depth := by
  induction depth generalizing entries with
  | zero =>
    have h_nil : entries = [] := List.length_eq_zero_iff.mp (by simpa using h_few)
    subst h_nil
    unfold plant
    simp [Tree.depth]
  | succ depth ih =>
    unfold plant
    split
    · simp [Tree.depth]
    · rw [Nat.pow_succ] at h_few
      have h_left := ih (entries.take (entries.length / 2)) (by simp; omega)
      have h_right := ih (entries.drop (entries.length / 2 + 1)) (by simp; omega)
      simp only [Tree.depth]
      omega

/-- The number of sectors that bytes need. -/
def sectorsOf (bytes : Nat) : Nat := (bytes + 511) / 512

/-- `compound.rs`: after bytes are added, the table has one number for each sector of the data. -/
theorem compound_sectors_match_the_table (data table bytes : Nat) (h : data = 512 * table) :
    512 * sectorsOf (data + bytes) = 512 * (table + sectorsOf bytes) := by
  simp only [sectorsOf]; omega

/-- `Sectors::add` in the table: each sector names the next one, and the last one `END`. -/
def nextSector (start count sector : Nat) : Nat :=
  if sector + 1 < start + count then sector + 1 else 0xFFFFFFFE

/-- `CompoundFile::chain`, with the length of the table as the most steps. -/
def chain (next : Nat → Nat) : Nat → Nat → List Nat
  | 0, _ => []
  | steps + 1, sector => if sector < 0xFFFFFFFC then sector :: chain next steps (next sector) else []

/-- `compound.rs`: the chain of a stream is read as it was written. -/
theorem compound_chain_round_trip (start count steps : Nat) (h_few : start + count ≤ 0xFFFFFFFC)
    (h_steps : count < steps) (h_some : 0 < count) :
    chain (nextSector start count) steps start = List.range' start count := by
  have walk : ∀ left sector steps, left < steps → sector + (left + 1) = start + count →
      chain (nextSector start count) (steps + 1) sector = List.range' sector (left + 1) := by
    intro left
    induction left with
    | zero =>
      intro sector steps h_lt h_end
      obtain ⟨steps, rfl⟩ : ∃ k, steps = k + 1 := ⟨steps - 1, by omega⟩
      have h_next : nextSector start count sector = 0xFFFFFFFE := by
        simp only [nextSector]; rw [ite_eq_right (by omega)]
      simp [chain, h_next, List.range', show sector < 0xFFFFFFFC by omega]
    | succ left ih =>
      intro sector steps h_lt h_end
      obtain ⟨steps, rfl⟩ : ∃ k, steps = k + 1 := ⟨steps - 1, by omega⟩
      rw [chain, ite_eq_left (by omega)]
      have h_next : nextSector start count sector = sector + 1 := by
        simp only [nextSector]; rw [ite_eq_left (by omega)]
      rw [h_next, ih (sector + 1) steps (by omega) (by omega)]
      simp [List.range']
  obtain ⟨count, rfl⟩ : ∃ k, count = k + 1 := ⟨count - 1, by omega⟩
  obtain ⟨steps, rfl⟩ : ∃ k, steps = k + 1 := ⟨steps - 1, by omega⟩
  exact walk count start steps (by omega) (by omega)

/-- `compound.rs`: reading a chain ends, whatever the table says. -/
theorem compound_chain_ends (next : Nat → Nat) (steps sector : Nat) : (chain next steps sector).length ≤ steps := by
  induction steps generalizing sector with
  | zero => simp [chain]
  | succ steps ih =>
    simp only [chain]
    split
    · simpa using ih (next sector)
    · simp

end FerroLean.Src.OpenXml.FerroUIOpenXmlEncryption.CompoundFile
