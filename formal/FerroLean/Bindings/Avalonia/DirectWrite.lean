import FerroLean.Bindings.Avalonia.SlotReading

/-!
  # FerroLean.Bindings.Avalonia.DirectWrite

  What .NET writes without a call (`FerroUI.Avalonia.Interop/FerroSlots.cs`, `Write`): a value over the one of a slot, or
  a new slot behind the used ones. Where `Write` takes the value, the store is afterwards exactly what the write of
  FerroUI makes of it, so every law of the store holds for both. Where it does not, nothing is changed.

  Outside of the model, and asked by the code: nobody borrows the value (the count in the meta word), the property has
  no coercion, does not inherit, and nobody hears its change.
-/

namespace FerroLean.Bindings.Avalonia.DirectWrite
open FerroLean.Src.FerroUIBase.CompactSlotStore FerroLean.Src.FerroUIBase.CompactSlotInvariant
open FerroLean.Src.FerroUIBase.CompactSlotWrites FerroLean.Bindings.Avalonia.SlotReading

/-- A value over the one of the lane `i`: the arena bit says where it lies. -/
def overwrite (s : Store) (i value : Nat) : Store :=
  if (s.lanes i).arena then { s with cells := fun a => if a = (s.lanes i).word then value else s.cells a }
  else { s with lanes := fun j => if j = i then { s.lanes i with word := value } else s.lanes j }

/-- A slot behind the used ones, for a value that lies in the slot itself. -/
def append (s : Store) (id value : Nat) : Store :=
  { s with lanes := fun i => if i = s.len then ⟨id, false, value⟩ else s.lanes i, len := s.len + 1,
           presence := s.presence ||| bit id }

/-- `Write`: the store afterwards, none where the value needs a call. `fits`: the answer has the meta word of a slot.
    `higher`: `FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES`. -/
def put (s : Store) (id value : Nat) (fits higher : Bool) : Option Store :=
  if seen s.presence id then (hit s id).map (fun i => overwrite s i value)
  else if fits = false ∨ s.len = 8 ∨ higher = true then none
  else some (append s id value)

variable {wide : Nat → Bool} {s t : Store}

/-- A value .NET writes itself leaves the store as the write of FerroUI leaves it. -/
theorem put_is_the_write_of_the_store (h : Sound wide s) (id value : Nat) (fits higher : Bool) (low : id < noId)
    (form : fits = true → wide id = false) (done : put s id value fits higher = some t) :
    t = step wide s (.write id value (!higher)) := by
  unfold put at done
  split at done
  · rename_i here
    rw [hit_is_find_lane s id low] at done
    cases lane : findLane s id with
    | none => rw [lane] at done; cases done
    | some i =>
      rw [lane] at done
      obtain ⟨used, mine⟩ := (find_lane_iff h id i).mp lane
      have arena := h.form i used
      rw [mine] at arena
      simp only [Option.map_some, Option.some.injEq] at done
      subst done
      simp [step, slotOf, here, lane, overwrite, replaceLane, arena]
  · rename_i unseen
    split at done
    · cases done
    · rename_i free
      simp only [not_or, Bool.not_eq_false, Bool.not_eq_true] at free
      obtain ⟨fit, room, below⟩ := free
      have off : seen s.presence id = false := by simpa using unseen
      obtain ⟨noLane, noRare⟩ := presence_has_no_false_negative h id off
      have len : s.len < 8 := by have := h.small; omega
      simp only [Option.some.injEq] at done
      subst done
      simp [step, slotOf, off, len, low, below, noLane, noRare, append, addLane, form fit]

/-- So what .NET writes keeps the store as a reader has to find it. -/
theorem put_is_sound (h : Sound wide s) (id value : Nat) (fits higher : Bool) (low : id < noId)
    (form : fits = true → wide id = false) (done : put s id value fits higher = some t) : Sound wide t := by
  rw [put_is_the_write_of_the_store h id value fits higher low form done]; exact step_is_sound h _

/-- And both sides read the value .NET wrote. -/
theorem what_is_put_is_read (id value : Nat) (higher : Bool) (low : id < noId) (clear : seen s.presence id = false)
    (done : put s id value true higher = some t) (h : Sound wide s) (narrow : wide id = false) :
    (find t id).1 = some value := by
  have sound := put_is_sound h id value true higher low (fun _ => narrow) done
  unfold put at done
  rw [ite_eq_right (by simp [clear])] at done
  split at done
  · cases done
  · simp only [Option.some.injEq] at done
    have lane : findLane t id = some s.len := by
      rw [find_lane_iff sound]; subst done; simp [append]
    have seen_ : seen t.presence id = true := by subst done; simp [append, seen_or]
    unfold find
    rw [ite_eq_right (by simp [seen_]), hit_is_find_lane t id low, lane]
    subst done
    simp [valueAt, append]

/-- Without the question for the frames above the local value, .NET would give an animated property a slot, where FerroUI
    gives it none. -/
theorem frames_above_have_to_be_asked :
    let s := new
    ((put s 5 7 true false).map (·.len), (step (fun _ => false) s (.write 5 7 false)).len) = (some 1, 0) := by decide

/-- A number of 65,536 and more looks like the one 65,536 below it, and has its bit: the write would reach the value of
    another property. `ferro_avalonia_slot_property` refuses such numbers. -/
theorem numbers_that_do_not_fit_reach_others :
    (65541 % 65536, 65541 % 64) = (5, 5 % 64) ∧
    (put (run (fun _ => false) [.write 5 1 true]) (65541 % 65536) 9 true false).map (fun t => (find t 5).1)
      = some (some 9) := by decide

end FerroLean.Bindings.Avalonia.DirectWrite
