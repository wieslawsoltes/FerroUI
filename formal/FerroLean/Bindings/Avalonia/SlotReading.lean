import FerroLean.Src.FerroUIBase.CompactSlotWrites

/-!
  # FerroLean.Bindings.Avalonia.SlotReading

  What .NET reads without a call (`shared::slots`, from which `FerroSlots` is written: `SlotOf`, `At` and `HasElsewhere`): the presence bit, the compare of
  eight numbers, the arena bit, and the pointer to the rare block for what is in no slot. For every state a store can
  be in between two of its steps, the answer is the one of FerroUI. No code of .NET runs inside a step: what calls out
  (a coercion, a notification) does so before or after it.
-/

namespace FerroLean.Bindings.Avalonia.SlotReading
open FerroLean.Src.FerroUIBase.CompactSlotStore FerroLean.Src.FerroUIBase.CompactSlotInvariant
open FerroLean.Src.FerroUIBase.CompactSlotSteps FerroLean.Src.FerroUIBase.CompactSlotWrites

/-- `Vector128.Equals` and the first bit that is set: all eight lanes, used or not. -/
def hit (s : Store) (id : Nat) : Option Nat := (List.range 8).find? (fun i => (s.lanes i).id == id)

/-- The address of the value: the payload, or where it points when the arena bit is set. -/
def valueAt (s : Store) (i : Nat) : Nat := if (s.lanes i).arena then s.cells (s.lanes i).word else (s.lanes i).word

/-- `FerroSlots.SlotOf`, `At` and `HasElsewhere`: the value, and whether it may be elsewhere. -/
def find (s : Store) (id : Nat) : Option Nat × Bool :=
  if seen s.presence id = false then (none, false)
  else match hit s id with
    | some i => (some (valueAt s i), false)
    | none => (none, s.rareBlock)

variable {wide : Nat → Bool} {s : Store}

theorem hit_is_find_lane (s : Store) (id : Nat) (low : id < noId) : hit s id = findLane s id := by
  simp [hit, findLane, Nat.not_le.mpr low]

theorem value_at_is_read_lane (h : Sound wide s) (id i : Nat) (found : findLane s id = some i) :
    valueAt s i = readLane wide s i id := by
  obtain ⟨used, mine⟩ := (find_lane_iff h id i).mp found
  simp only [valueAt, readLane, h.form i used, mine]

/-- A value that is found is the one FerroUI has. -/
theorem found_value_is_the_own_one (h : Sound wide s) (id v : Nat) (low : id < noId) (found : (find s id).1 = some v) :
    own wide s id = some v := by
  unfold find at found
  split at found
  · cases found
  · rename_i here
    rw [hit_is_find_lane s id low] at found
    unfold own
    rw [ite_eq_left (by simpa using here)]
    cases lane : findLane s id with
    | none => rw [lane] at found; cases found
    | some i => rw [lane] at found; simpa [value_at_is_read_lane h id i lane] using found

/-- Nothing found, and nothing elsewhere: the object has no value of its own. No call is needed. -/
theorem nothing_found_is_unset (h : Sound wide s) (id : Nat) (low : id < noId) (nothing : find s id = (none, false)) :
    own wide s id = none := by
  unfold find at nothing
  split at nothing
  · rename_i unseen; simp [own, unseen]
  · rw [hit_is_find_lane s id low] at nothing
    cases lane : findLane s id with
    | some i => rw [lane] at nothing; simp at nothing
    | none =>
      rw [lane] at nothing
      have off : s.rareBlock = false := by simpa using nothing
      have flag : s.rareFlag = false := by
        cases c : s.rareFlag with
        | false => rfl
        | true => rw [h.block c] at off; cases off
      simp [own, lane, rareOf, flag]

/-- The same with the exact flag (`FLAG_HAS_RARE_VALUES`, bit 26 of `packed`) in place of the pointer to the block:
    still right, and never a call that the pointer would have saved. -/
def findExact (s : Store) (id : Nat) : Option Nat × Bool :=
  if seen s.presence id = false then (none, false)
  else match hit s id with
    | some i => (some (valueAt s i), false)
    | none => (none, s.rareFlag)

theorem exact_flag_is_right_and_calls_less (h : Sound wide s) (id : Nat) (low : id < noId) :
    (findExact s id).1 = (find s id).1 ∧ ((findExact s id).2 = true → (find s id).2 = true) ∧
    (findExact s id = (none, false) → own wide s id = none) := by
  refine ⟨?_, ?_, ?_⟩
  · unfold findExact find; split
    · rfl
    · split <;> rfl
  · unfold findExact find; split
    · exact fun c => c
    · split
      · exact fun c => c
      · exact fun c => h.block c
  · intro nothing
    unfold findExact at nothing
    split at nothing
    · rename_i unseen; simp [own, unseen]
    · rw [hit_is_find_lane s id low] at nothing
      cases lane : findLane s id with
      | some i => rw [lane] at nothing; simp at nothing
      | none => rw [lane] at nothing; simp [own, lane, rareOf, show s.rareFlag = false by simpa using nothing]

/-- The block is there without a value in it (instance data, a frame, a cached look-up): the pointer makes a call for a
    property that only shares its bit with another one, the flag does not. -/
theorem pointer_calls_where_the_flag_does_not :
    let s := run (fun _ => false) [.write 1 5 true, .makeRare]
    find s 65 = (none, true) ∧ findExact s 65 = (none, false) := by decide

/-- The compare alone finds what is in a slot: the filter only saves the compare, so it may come after it. -/
theorem slots_may_be_compared_first (h : Sound wide s) (id i : Nat) (low : id < noId) (there : hit s id = some i) :
    seen s.presence id = true := by
  rw [hit_is_find_lane s id low] at there
  obtain ⟨used, mine⟩ := (find_lane_iff h id i).mp there
  rw [← mine]; exact h.laneSeen i used

/-- Why a number has to be below 65535: the unused lanes have that one. With the bit of another property there, the
    compare finds an unused lane. -/
theorem number_of_unused_lanes_is_found :
    find (run (fun _ => false) [.write 63 7 true]) 65535 = (some 0, false) := by decide

/-- A value given with `set_current_value` has no slot. So what is in a slot is a local value with nothing over it: its
    priority, its base value, and that it is set and not animated are known without a call. -/
theorem current_value_has_no_slot (h : Sound wide s) (id value i : Nat) (hi : i < (step wide s (.setCurrent id value)).len) :
    ((step wide s (.setCurrent id value)).lanes i).id ≠ id := by
  have shape : (step wide s (.setCurrent id value)).len = (promote wide s id).len ∧
      (step wide s (.setCurrent id value)).lanes = (promote wide s id).lanes := by
    simp only [step, writeRare]; split <;> exact ⟨rfl, rfl⟩
  rw [shape.1] at hi; rw [shape.2]
  exact promoted_has_no_lane h id i hi

/-- `clear` on a property without its bit changes nothing: the call can be left out. -/
theorem clearing_an_unseen_property_changes_nothing (id : Nat) (unseen : seen s.presence id = false) :
    step wide s (.clear id) = s := by
  simp [step, slotOf, unseen]

/-- While a value moves from its slot to the rare block there is a state in which it is in neither: there a reader would
    take it for unset. It lies inside `promote_inline_slot`, which calls nobody. -/
theorem promotion_has_a_gap :
    let s := run (fun _ => false) [.write 1 5 true]
    find s 1 = (some 5, false) ∧ find (takeLane s 0) 1 = (none, false) ∧
    own (fun _ => false) (promote (fun _ => false) s 1) 1 = some 5 := by decide

/-- For every history of a store: what .NET reads is what FerroUI has, or .NET is told to ask. -/
theorem every_read_agrees (wide : Nat → Bool) (ops : List Op) (id : Nat) (low : id < noId) :
    (∀ v, (find (run wide ops) id).1 = some v → own wide (run wide ops) id = some v) ∧
    (find (run wide ops) id = (none, false) → own wide (run wide ops) id = none) :=
  ⟨fun v => found_value_is_the_own_one (every_store_is_sound ops) id v low, nothing_found_is_unset (every_store_is_sound ops) id low⟩

end FerroLean.Bindings.Avalonia.SlotReading
