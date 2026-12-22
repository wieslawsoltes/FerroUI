/-!
  # FerroLean.Bindings.Avalonia.SecondHalves

  A write of .NET that gives two properties a value (`ferro_avalonia_slot_write_both`): the one of .NET first, and then the one of FerroUI beside it
  (`second_half` in `native/src/store.rs`). The change of the first may wait in the room of the write until both have the value. While the second one
  gets it a class of FerroUI may correct the value, as a text box does that takes no letters: that comes back to the property of .NET as a change of
  its own, which .NET has to hear after the one that waits.

  So a change of the second half tells what waits first (`deliver`). Then handlers hear each value the property of .NET had, once and in order,
  whichever of the changes wait. And what waits is marked as one FerroUI has already (`GIVEN`): .NET does not send it on, over the correction.
-/

namespace FerroLean.Bindings.Avalonia.SecondHalves

structure State where
  /-- The value of the property of FerroUI. -/
  own : Nat := 0
  /-- The value of the property of .NET. -/
  net : Nat := 0
  /-- The change that waits in the room of the write. -/
  room : Option Nat := none
  /-- What the handlers of .NET heard, the last one first. -/
  heard : List Nat := []

/-- `deliver`: what waits is told, by a callback or with the answer of the write. -/
def deliver (s : State) : State :=
  match s.room with
  | none => s
  | some v => { s with room := none, heard := v :: s.heard }

/-- What the handlers have heard when nothing waits any more. -/
def told (s : State) : List Nat := s.room.toList ++ s.heard

/-- The property of .NET has another value, of which the change waits or is told at once. -/
def put (s : State) (v : Nat) (waits : Bool) : State :=
  if waits then { s with net := v, room := some v } else { s with net := v, heard := v :: s.heard }

/-- `tell`: an equal value is no change. `inOrder`: what waits is told before. -/
def changed (inOrder : Bool) (s : State) (v : Nat) (waits : Bool) : State :=
  if v = s.net then s else put (if inOrder then deliver s else s) v waits

/-- The property of FerroUI has a value. -/
def give (s : State) (v : Nat) : State := { s with own := v }

/-- A class of FerroUI gives its property another value than it got, which goes back to the one of .NET. -/
def correct (inOrder : Bool) (s : State) (c : Nat × Bool) : State := changed inOrder (give s c.1) c.1 c.2

/-- The write of `v`, with what the classes of FerroUI make of it, each with whether its change waits. -/
def write (inOrder : Bool) (s : State) (v : Nat × Bool) (corrections : List (Nat × Bool)) : State :=
  deliver (corrections.foldl (correct inOrder) (give (changed inOrder s v.1 v.2) v.1))

/-- The values a property has one after the other, without those that are no change. -/
def steps (now : Nat) : List Nat → List Nat
  | [] => []
  | v :: rest => (if v = now then [] else [v]) ++ steps v rest

theorem what_waits_is_heard (s : State) : (deliver s).heard = told s := by
  obtain ⟨own, net, room, heard⟩ := s
  cases room <;> simp [deliver, told]

theorem hearing_changes_no_value (s : State) : (deliver s).own = s.own ∧ (deliver s).net = s.net := by
  obtain ⟨own, net, room, heard⟩ := s
  cases room <;> simp [deliver]

theorem the_value_is_there (inOrder : Bool) (s : State) (v : Nat) (waits : Bool) : (changed inOrder s v waits).net = v := by
  unfold changed
  by_cases h : v = s.net
  · rw [ite_eq_left h]; exact h.symm
  · rw [ite_eq_right h]; cases waits <;> simp [put]

theorem the_other_value_stays (inOrder : Bool) (s : State) (v : Nat) (waits : Bool) : (changed inOrder s v waits).own = s.own := by
  have same := (hearing_changes_no_value s).1
  unfold changed
  by_cases h : v = s.net
  · simp [h]
  · cases inOrder <;> cases waits <;> simp [h, put, same]

/-- A change is heard after the one that waits, whether it waits itself or not. -/
theorem a_change_is_heard_after_the_others (s : State) (v : Nat) (waits : Bool) :
    told (changed true s v waits) = if v = s.net then told s else v :: told s := by
  obtain ⟨own, net, room, heard⟩ := s
  by_cases h : v = net
  · subst h; simp [changed]
  · cases room <;> cases waits <;> simp [changed, put, deliver, told, h]

theorem corrections_are_heard_in_order (corrections : List (Nat × Bool)) :
    ∀ s : State, told (corrections.foldl (correct true) s) = (steps s.net (corrections.map Prod.fst)).reverse ++ told s := by
  induction corrections with
  | nil => intro s; simp [steps]
  | cons c rest ih =>
    intro s
    have net : (correct true s c).net = c.1 := the_value_is_there true (give s c.1) c.1 c.2
    have hears : told (correct true s c) = if c.1 = s.net then told s else c.1 :: told s :=
      a_change_is_heard_after_the_others (give s c.1) c.1 c.2
    rw [List.foldl_cons, ih, net, hears]
    by_cases h : c.1 = s.net <;> simp [steps, h]

/-- The handlers of .NET hear every value its property had, once and in the order it had them, whichever of the changes wait. -/
theorem each_change_is_heard_once_and_in_order (s : State) (v : Nat × Bool) (corrections : List (Nat × Bool)) :
    (write true s v corrections).heard = (steps s.net (v.1 :: corrections.map Prod.fst)).reverse ++ told s := by
  have net : (give (changed true s v.1 v.2) v.1).net = v.1 := the_value_is_there true s v.1 v.2
  have hears : told (give (changed true s v.1 v.2) v.1) = if v.1 = s.net then told s else v.1 :: told s :=
    a_change_is_heard_after_the_others s v.1 v.2
  unfold write
  rw [what_waits_is_heard, corrections_are_heard_in_order, net, hears]
  by_cases h : v.1 = s.net <;> simp [steps, h]

/-- So a change that waits makes no difference to one that is told at once. -/
theorem waiting_is_heard_by_nobody (s : State) (v : Nat) (one other : Bool) (corrections others : List (Nat × Bool))
    (same : corrections.map Prod.fst = others.map Prod.fst) :
    (write true s (v, one) corrections).heard = (write true s (v, other) others).heard := by
  simp only [each_change_is_heard_once_and_in_order, same]

theorem corrections_leave_one_value (inOrder : Bool) (corrections : List (Nat × Bool)) :
    ∀ s : State, s.own = s.net → (corrections.foldl (correct inOrder) s).own = (corrections.foldl (correct inOrder) s).net := by
  induction corrections with
  | nil => intro s is; exact is
  | cons c rest ih =>
    intro s _
    rw [List.foldl_cons]
    exact ih (correct inOrder s c)
      (Eq.trans (the_other_value_stays inOrder (give s c.1) c.1 c.2) (the_value_is_there inOrder (give s c.1) c.1 c.2).symm)

/-- Both properties have one value after the write, whatever a class of FerroUI made of it. -/
theorem both_have_the_corrected_value (inOrder : Bool) (s : State) (v : Nat × Bool) (corrections : List (Nat × Bool)) :
    (write inOrder s v corrections).own = (write inOrder s v corrections).net := by
  have after := corrections_leave_one_value inOrder corrections (give (changed inOrder s v.1 v.2) v.1) (the_value_is_there inOrder s v.1 v.2).symm
  have last := hearing_changes_no_value (corrections.foldl (correct inOrder) (give (changed inOrder s v.1 v.2) v.1))
  exact last.1.trans (after.trans last.2.symm)

/-- Counterexample: a correction that is told while the first change waits. The handlers hear 7 and then 5, and the property has 7. -/
theorem without_the_order_the_older_value_is_heard_last :
    (write false {} (5, true) [(7, false)]).heard = [5, 7] ∧ (write false {} (5, true) [(7, false)]).net = 7 ∧
      (write true {} (5, true) [(7, false)]).heard = [7, 5] := by decide

/-- What .NET does with a change that is not marked: it sends the value on to the property of FerroUI. -/
def sentOn (s : State) : State :=
  match s.room with
  | none => s
  | some v => give (deliver s) v

/-- Counterexample: without the mark the first value goes over its correction. FerroUI has 5, and .NET 7. -/
theorem an_unmarked_change_undoes_the_correction :
    ((put (sentOn (give (give (changed true {} 5 true) 5) 7)) 7 false).own, (put (sentOn (give (give (changed true {} 5 true) 5) 7)) 7 false).net) = (5, 7) := by
  decide

end FerroLean.Bindings.Avalonia.SecondHalves
