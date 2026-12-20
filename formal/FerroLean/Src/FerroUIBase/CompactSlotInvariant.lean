import FerroLean.Src.FerroUIBase.CompactSlotStore

/-!
  # FerroLean.Src.FerroUIBase.CompactSlotInvariant

  What holds for a value store in every state a reader of its memory can meet
  (`src/FerroUI.Base/property_store/value_store.rs`), and that each step of the store keeps it.
-/

namespace FerroLean.Src.FerroUIBase.CompactSlotInvariant
open FerroLean.Src.FerroUIBase.CompactSlotStore

structure Sound (wide : Nat → Bool) (s : Store) : Prop where
  small : s.len ≤ 8
  low : ∀ i, i < s.len → (s.lanes i).id < noId
  rest : ∀ i, s.len ≤ i → s.lanes i = unused
  once : ∀ i j, i < s.len → j < s.len → (s.lanes i).id = (s.lanes j).id → i = j
  laneSeen : ∀ i, i < s.len → seen s.presence (s.lanes i).id = true
  rareSeen : ∀ id, id ∈ s.rare.map (·.1) → seen s.presence id = true
  apart : ∀ id, id ∈ s.rare.map (·.1) → ∀ i, i < s.len → (s.lanes i).id ≠ id
  rareOnce : (s.rare.map (·.1)).Nodup
  flag : s.rareFlag = !s.rare.isEmpty
  block : s.rareFlag = true → s.rareBlock = true
  form : ∀ i, i < s.len → (s.lanes i).arena = wide (s.lanes i).id
  cellLow : ∀ i, i < s.len → (s.lanes i).arena = true → (s.lanes i).word < s.next
  cellOnce : ∀ i j, i < s.len → j < s.len → (s.lanes i).arena = true → (s.lanes j).arena = true →
    (s.lanes i).word = (s.lanes j).word → i = j

variable {wide : Nat → Bool} {s : Store}

theorem new_is_sound : Sound wide new := by
  constructor <;> simp [new, unused]

/-- The compare of the eight lanes finds exactly the used lane with the number. -/
theorem find_lane_iff (h : Sound wide s) (id i : Nat) :
    findLane s id = some i ↔ i < s.len ∧ (s.lanes i).id = id := by
  constructor
  · intro hf
    unfold findLane at hf
    split at hf
    · simp at hf
    · rename_i hid
      have hp := List.find?_some hf
      have heq : (s.lanes i).id = id := by simpa using hp
      refine ⟨?_, heq⟩
      by_cases hi : i < s.len
      · exact hi
      · rw [h.rest i (by omega)] at heq
        simp only [unused] at heq
        omega
  · rintro ⟨hi, heq⟩
    have hl := h.low i hi
    have hs := h.small
    unfold findLane
    rw [ite_eq_right (by omega)]
    cases hf : (List.range 8).find? (fun i => (s.lanes i).id == id) with
    | none =>
      have := List.find?_eq_none.mp hf i (List.mem_range.mpr (by omega))
      simp [heq] at this
    | some j =>
      have hp := List.find?_some hf
      have hj : (s.lanes j).id = id := by simpa using hp
      have hjl : j < s.len := by
        by_cases hjl : j < s.len
        · exact hjl
        · rw [h.rest j (by omega)] at hj
          simp only [unused] at hj
          omega
      rw [h.once j i hjl hi (by omega)]

theorem find_lane_none (h : Sound wide s) (id : Nat) :
    findLane s id = none ↔ ∀ i, i < s.len → (s.lanes i).id ≠ id := by
  constructor
  · intro hf i hi he
    rw [(find_lane_iff h id i).mpr ⟨hi, he⟩] at hf
    cases hf
  · intro hn
    cases hf : findLane s id with
    | none => rfl
    | some i => exact absurd ((find_lane_iff h id i).mp hf).2 (hn i ((find_lane_iff h id i).mp hf).1)

theorem rare_of_none_iff (h : Sound wide s) (id : Nat) : rareOf s id = none ↔ id ∉ s.rare.map (·.1) := by
  have keys : ∀ l : List (Nat × Nat), l.lookup id = none ↔ id ∉ l.map (·.1) := by
    intro l
    induction l with
    | nil => simp
    | cons e rest ih =>
      by_cases c : id = e.1
      · simp [List.lookup, c]
      · have : (id == e.1) = false := by simpa using c
        simp only [List.lookup, this, List.map_cons, List.mem_cons, not_or, ih]
        exact ⟨fun x => ⟨c, x⟩, fun x => x.2⟩
  unfold rareOf
  split
  · exact keys s.rare
  · rename_i off
    have empty : s.rare = [] := by
      have := h.flag
      rw [Bool.not_eq_true] at off
      rw [off] at this
      simpa using this
    simp [empty]

theorem rare_lookup_some (h : Sound wide s) (id v : Nat) (hl : rareOf s id = some v) : id ∈ s.rare.map (·.1) := by
  by_cases c : id ∈ s.rare.map (·.1)
  · exact c
  · rw [(rare_of_none_iff h id).mpr c] at hl; cases hl

/-- `bloom_mask` has no false negative: a property whose bit is not set has no value in the store. -/
theorem presence_has_no_false_negative (h : Sound wide s) (id : Nat) (unseen : seen s.presence id = false) :
    findLane s id = none ∧ rareOf s id = none := by
  constructor
  · rw [find_lane_none h]
    intro i hi he
    have := h.laneSeen i hi
    rw [he, unseen] at this
    cases this
  · cases hr : rareOf s id with
    | none => rfl
    | some v =>
      have := h.rareSeen id (rare_lookup_some h id v hr)
      rw [unseen] at this
      cases this

theorem slot_of_is_find_lane (h : Sound wide s) (id : Nat) : slotOf s id = findLane s id := by
  unfold slotOf
  split
  · rfl
  · rename_i hs
    exact (presence_has_no_false_negative h id (by simpa using hs)).1.symm

theorem used_ids_mem (s : Store) (id : Nat) : id ∈ usedIds s ↔ ∃ i, i < s.len ∧ (s.lanes i).id = id := by
  simp [usedIds]

end FerroLean.Src.FerroUIBase.CompactSlotInvariant
