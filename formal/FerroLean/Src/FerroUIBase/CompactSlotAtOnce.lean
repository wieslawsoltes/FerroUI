import FerroLean.Src.FerroUIBase.CompactSlotWrites

/-!
  # FerroLean.Src.FerroUIBase.CompactSlotAtOnce

  The first local value of a property asks the presence filter alone where the property goes (`is_slot_free_at_once` in
  `src/FerroUI.Base/property_store/value_store.rs`), and looks at the slots and the rare block only where the filter has the bit.

  The filter has no false negative, so the answer is the one the look gives: the value gets a slot of its own, and the value before it is the
  default value.
-/

namespace FerroLean.Src.FerroUIBase.CompactSlotAtOnce
open FerroLean.Src.FerroUIBase.CompactSlotStore FerroLean.Src.FerroUIBase.CompactSlotInvariant

variable {wide : Nat → Bool} {s : Store}

/-- `is_slot_free_at_once`. `free` is what else is asked: a value that fits a slot, no coercion and no frame of an animation. -/
def atOnce (s : Store) (id : Nat) (free : Bool) : Bool := !seen s.presence id && decide (s.len < 8) && decide (id < noId) && free

theorem at_once_there_is_nothing (s : Store) (id : Nat) (free : Bool) (once : atOnce s id free = true) :
    own wide s id = none := by
  simp only [atOnce, Bool.and_eq_true, Bool.not_eq_true'] at once
  simp [own, once.1.1.1]

/-- A write that asks the filter alone does what the one that looks does. -/
theorem at_once_it_is_the_same_write (sound : Sound wide s) (id value : Nat) (free : Bool) (once : atOnce s id free = true) :
    step wide s (.write id value free) = addLane wide s id value := by
  simp only [atOnce, Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq] at once
  obtain ⟨⟨⟨unseen, room⟩, low⟩, is⟩ := once
  have ⟨lane, rare⟩ := presence_has_no_false_negative sound id unseen
  simp [step, slotOf, unseen, room, low, is, lane, rare]

/-- In every state a store can be in. -/
theorem every_first_write_is_that (ops : List Op) (id value : Nat) (free : Bool) (once : atOnce (run wide ops) id free = true) :
    step wide (run wide ops) (.write id value free) = addLane wide (run wide ops) id value ∧ own wide (run wide ops) id = none :=
  ⟨at_once_it_is_the_same_write (CompactSlotWrites.every_store_is_sound ops) id value free once,
    at_once_there_is_nothing (run wide ops) id free once⟩

end FerroLean.Src.FerroUIBase.CompactSlotAtOnce
