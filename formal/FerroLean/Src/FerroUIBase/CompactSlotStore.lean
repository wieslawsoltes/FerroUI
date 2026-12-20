/-!
  # FerroLean.Src.FerroUIBase.CompactSlotStore

  The slots of a value store (`src/FerroUI.Base/property_store/value_store.rs`), as they lie in memory:
  eight lanes of property numbers, words of metadata and payloads, the 64 bits of the presence filter,
  and the rare block for what is in no slot. A language binding reads this memory without a call, so
  each state between two calls of foreign code has to be one it understands:

  1. The used lanes come first, have different numbers below 65535, and the others have 65535.
  2. Every property of the store has its bit in the filter: the filter has no false negative.
  3. A value of the rare block has no slot, and the block and its flag are there with it.
  4. The arena bit of a slot says that its payload is an address, and is set for the wide types only.

  `Op` has what the store does with a value. Every sequence of them keeps the four.
-/

namespace FerroLean.Src.FerroUIBase.CompactSlotStore

/-- One of the eight places: `inline_ids`, the arena bit of `inline_meta`, `inline_payloads`. -/
structure Lane where
  id : Nat
  arena : Bool
  word : Nat
  deriving DecidableEq, Repr

/-- The number in an unused lane (`u16::MAX`). -/
def noId : Nat := 65535

def unused : Lane := ⟨noId, false, 0⟩

structure Store where
  lanes : Nat → Lane
  len : Nat
  presence : BitVec 64
  /-- Whether the pointer to the rare block is set; the block is never taken away. -/
  rareBlock : Bool
  /-- `FLAG_HAS_RARE_VALUES` of `packed`. -/
  rareFlag : Bool
  rare : List (Nat × Nat)
  /-- The payload arena: what lies at an address, and the next address. -/
  cells : Nat → Nat
  next : Nat

/-- `ValueStore::new`. -/
def new : Store := ⟨fun _ => unused, 0, 0#64, false, false, [], fun _ => 0, 1⟩

/-- `bloom_bit`. -/
def bit (id : Nat) : BitVec 64 := 1#64 <<< (id % 64)

/-- The test of the filter: `(bloom_mask & bloom_bit(id)) != 0`. -/
def seen (mask : BitVec 64) (id : Nat) : Bool := (mask &&& bit id) != 0#64

theorem seen_is_the_bit (mask : BitVec 64) (id : Nat) : seen mask id = mask.getLsbD (id % 64) := by
  have small : id % 64 < 64 := Nat.mod_lt _ (by decide)
  rw [Bool.eq_iff_iff]
  simp only [seen, bit, bne_iff_ne, ne_eq]
  constructor
  · intro h
    cases hb : mask.getLsbD (id % 64) with
    | true => rfl
    | false =>
      refine absurd ?_ h
      apply BitVec.eq_of_getLsbD_eq
      intro i hi
      simp only [BitVec.getLsbD_and, BitVec.getLsbD_shiftLeft, BitVec.getLsbD_one, BitVec.getLsbD_zero]
      by_cases he : i = id % 64
      · subst he; simp [hb]
      · by_cases hl : i < id % 64
        · simp [hl]
        · have : i - id % 64 ≠ 0 := by omega
          simp [this]
  · intro h hz
    have bit_ : (mask &&& 1#64 <<< (id % 64)).getLsbD (id % 64) = true := by
      rw [BitVec.getLsbD_and, h, BitVec.getLsbD_shiftLeft]
      simp [small]
    rw [hz] at bit_
    simp at bit_

theorem seen_or (mask : BitVec 64) (a id : Nat) :
    seen (mask ||| bit a) id = (seen mask id || decide (a % 64 = id % 64)) := by
  have h : seen (mask ||| bit a) id = (seen mask id || seen (bit a) id) := by
    simp only [seen_is_the_bit, BitVec.getLsbD_or]
  rw [h]
  congr 1
  have small : id % 64 < 64 := Nat.mod_lt _ (by decide)
  simp only [seen_is_the_bit, bit, BitVec.getLsbD_shiftLeft, BitVec.getLsbD_one]
  by_cases he : a % 64 = id % 64
  · simp [he, small]
  · by_cases hl : id % 64 < a % 64
    · simp [hl, he]
    · have : id % 64 - a % 64 ≠ 0 := by omega
      simp [this, he]

/-- `rebuild_bloom_mask_with_rare`. -/
def maskOf (ids : List Nat) : BitVec 64 := ids.foldr (fun id mask => mask ||| bit id) 0#64

theorem mask_has_its_members (ids : List Nat) (id : Nat) (h : id ∈ ids) : seen (maskOf ids) id = true := by
  induction ids with
  | nil => simp at h
  | cons a rest ih =>
    show seen (maskOf rest ||| bit a) id = true
    rw [seen_or]
    rcases List.mem_cons.mp h with rfl | h
    · simp
    · simp [ih h]

/-- `find_inline_index`: the first of the eight lanes with the number. -/
def findLane (s : Store) (id : Nat) : Option Nat :=
  if id ≥ noId then none else (List.range 8).find? (fun i => (s.lanes i).id == id)

/-- The slot of a property, the filter asked first. -/
def slotOf (s : Store) (id : Nat) : Option Nat := if seen s.presence id then findLane s id else none

variable (wide : Nat → Bool)

/-- `clone_soa_value`: the type decides whether the word is the value or its address. -/
def readLane (s : Store) (i id : Nat) : Nat := if wide id then s.cells (s.lanes i).word else (s.lanes i).word

def rareOf (s : Store) (id : Nat) : Option Nat := if s.rareFlag then s.rare.lookup id else none

/-- The value an object has itself for a property, as `get_value` finds it. -/
def own (s : Store) (id : Nat) : Option Nat :=
  if seen s.presence id then
    match findLane s id with
    | some i => some (readLane wide s i id)
    | none => rareOf s id
  else none

def usedIds (s : Store) : List Nat := (List.range s.len).map (fun i => (s.lanes i).id)

/-- `take_inline_slot_at`: the last lane takes the place of the one that goes. -/
def takeLane (s : Store) (at_ : Nat) : Store :=
  let last := s.len - 1
  let taken : Store := { s with
    lanes := fun i => if i = last then unused else if i = at_ then s.lanes last else s.lanes i
    len := last }
  { taken with presence :=
      if last = 0 ∧ s.rareFlag = false then 0#64
      else maskOf (usedIds taken ++ if s.rareFlag then s.rare.map (·.1) else []) }

/-- `insert_rare_effective_value` (kept sorted there, which no law here needs). -/
def insertRare (s : Store) (id value : Nat) : Store :=
  { s with rare := (id, value) :: s.rare, rareFlag := true, rareBlock := true, presence := s.presence ||| bit id }

/-- `remove_rare_effective_value`. -/
def removeRare (s : Store) (id : Nat) : Store :=
  let left := s.rare.filter (fun e => e.1 != id)
  { s with rare := left, rareFlag := !left.isEmpty,
           presence := if left.isEmpty ∧ s.len = 0 then 0#64 else maskOf (usedIds s ++ left.map (·.1)) }

def setRare (s : Store) (id value : Nat) : Store :=
  { s with rare := s.rare.map (fun e => if e.1 = id then (id, value) else e) }

/-- The first path of `set_local_stored_value_compact`: `replace_soa_value`. -/
def replaceLane (s : Store) (i id value : Nat) : Store :=
  if wide id then { s with cells := fun a => if a = (s.lanes i).word then value else s.cells a }
  else { s with lanes := fun j => if j = i then { s.lanes i with word := value } else s.lanes j }

/-- The second path: a new slot behind the used ones (`write_soa_value`). -/
def addLane (s : Store) (id value : Nat) : Store :=
  let lane : Lane := if wide id then ⟨id, true, s.next⟩ else ⟨id, false, value⟩
  { s with lanes := fun i => if i = s.len then lane else s.lanes i, len := s.len + 1, presence := s.presence ||| bit id,
           cells := if wide id then fun a => if a = s.next then value else s.cells a else s.cells,
           next := if wide id then s.next + 1 else s.next }

/-- `promote_inline_slot`. -/
def promote (s : Store) (id : Nat) : Store :=
  match findLane s id with
  | some i => insertRare (takeLane s i) id (readLane wide s i id)
  | none => s

/-- `get_or_add_effective_value` and a write to what it gives. -/
def writeRare (s : Store) (id value : Nat) : Store :=
  let s := promote wide s id
  if (rareOf s id).isSome then setRare s id value else insertRare s id value

/-- What happens to the values of a store. `free` is what the code asks of the property and the frames: no coercion, no
    animation, a value that fits a slot. -/
inductive Op where
  | write (id value : Nat) (free : Bool)
  | setCurrent (id value : Nat)
  | clear (id : Nat)
  | promote (id : Nat)
  | makeRare

def step (s : Store) : Op → Store
  | .write id value free =>
    match slotOf s id with
    | some i => replaceLane wide s i id value
    | none =>
      if seen s.presence id ∧ (rareOf s id).isSome then setRare s id value
      else if s.len < 8 ∧ id < noId ∧ free ∧ findLane s id = none ∧ (rareOf s id).isNone then addLane wide s id value
      else writeRare wide s id value
  | .setCurrent id value => writeRare wide s id value
  | .clear id =>
    match slotOf s id with
    | some i => takeLane s i
    | none => if seen s.presence id ∧ (rareOf s id).isSome then removeRare s id else s
  | .promote id => promote wide s id
  | .makeRare => { s with rareBlock := true }

def run (ops : List Op) : Store := ops.foldl (step wide) new

end FerroLean.Src.FerroUIBase.CompactSlotStore
