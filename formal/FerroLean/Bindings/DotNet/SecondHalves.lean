/-!
  # FerroLean.Bindings.DotNet.SecondHalves

  A write of .NET that gives two properties a value (`ferro_avalonia_slot_write_both`): the one of .NET first, and then the one of FerroUI beside it
  (`second_half` in `native/src/store.rs`). The change of the first may wait in the room of the write until both have the value. While the second one
  gets it a class of FerroUI may correct the value, as a text box does that takes no letters: that comes back to the property of .NET as a change of
  its own, which .NET has to hear after the one that waits.

  So a change of the second half tells what waits first (`deliver`). Then handlers hear each value the property of .NET had, once and in order,
  whichever of the changes wait. And what waits is marked as one FerroUI has already (`GIVEN`): .NET does not send it on, over the correction.

  Handlers may write, too, and the property of FerroUI may have a value before that the one of .NET has not. The second part has the whole table: what
  both have before the write, what is written, when .NET is told, and what a handler does then. One rule leaves both with one value and one kind in every
  row (`write_two` in `native/src/slots.rs`): FerroUI's half is written if .NET's property has a value of the written kind when nobody is told any more, and
  FerroUI's does not have it. Each of the conditions that were there before is wrong in some row.
-/

namespace FerroLean.Bindings.DotNet.SecondHalves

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

/-! ### What a write leaves in both properties, whatever a handler does meanwhile -/

/-- A value an object has itself: its own, or a current one (`SetCurrentValue`). -/
inductive Kind where
  | own
  | current
  deriving DecidableEq

/-- What an object has itself for a property. Without it the property shows what a style, a theme or an element above gives, which is nobody's here. -/
abbrev Has := Option (Nat × Kind)

structure Both where
  net : Has
  ferro : Has
  deriving DecidableEq

/-- When .NET hears of the change of its property: when both have the value, at once, or never, since the property showed that value before. -/
inductive Hears where
  | atTheEnd
  | atOnce
  | never
  deriving DecidableEq

/-- What a handler does with the property while it is told. Its write is one of both, for which this law holds again. -/
inductive Does where
  | nothing
  | gives (value : Nat) (kind : Kind)
  | clears

def act (s : Both) : Does → Both
  | .nothing => s
  | .gives v k => ⟨some (v, k), some (v, k)⟩
  | .clears => ⟨none, none⟩

/-- What both have before the half of FerroUI is asked for: .NET's property has the value. Who is told at once gives it to FerroUI's (`ValueChanged`) before a
handler acts. -/
def halfway (s : Both) (v : Nat) (k : Kind) (hears : Hears) (handler : Does) : Both :=
  match hears with
  | .atOnce => act ⟨some (v, k), some (v, k)⟩ handler
  | _ => { s with net := some (v, k) }

/-- Whether FerroUI's half is still to be written. -/
abbrev Rule := (value : Nat) → Kind → Hears → Both → Bool

def isOfKind (k : Kind) (one : Has) : Bool := one.map Prod.snd = some k

/-- The rule of `write_two`: .NET's property has a value of the kind, and FerroUI's has it not. After a change that was told no value is compared: one of that
kind there is the one .NET gave or a handler. Where nobody was told a current value that is no new one (`is_new`) is one both have already, which spares the
comparison. -/
def rule : Rule := fun v k hears s =>
  match hears with
  | .atTheEnd => true
  | .atOnce => isOfKind k s.net && !isOfKind k s.ferro
  | .never => isOfKind k s.net && s.ferro != some (v, k)

def writeTwo (rule : Rule) (s : Both) (v : Nat) (k : Kind) (hears : Hears) (handler : Does) : Both :=
  let half := halfway s v k hears handler
  if rule v k hears half then { half with ferro := some (v, k) } else half

/-- In every row of the table both properties end with one value and one kind. -/
theorem every_write_leaves_one_value_and_one_kind (s : Both) (v : Nat) (k : Kind) (hears : Hears) (handler : Does) :
    (writeTwo rule s v k hears handler).ferro = (writeTwo rule s v k hears handler).net := by
  cases hears with
  | atTheEnd => simp [writeTwo, rule, halfway]
  | atOnce => cases handler with
    | nothing => simp [writeTwo, rule, halfway, act]
    | gives value kind => cases k <;> cases kind <;> simp [writeTwo, rule, halfway, act, isOfKind]
    | clears => simp [writeTwo, rule, halfway, act, isOfKind]
  | never =>
    by_cases h : s.ferro = some (v, k)
    · simp [writeTwo, rule, halfway, h]
    · simp [writeTwo, rule, halfway, isOfKind, h]

/-- And that is what was written last: by the handler, or else by the write. -/
theorem what_was_written_last_is_there (s : Both) (v : Nat) (k : Kind) (hears : Hears) (handler : Does) :
    (writeTwo rule s v k hears handler).net =
      if hears = .atOnce then (act ⟨some (v, k), some (v, k)⟩ handler).net else some (v, k) := by
  have halfOnly : (writeTwo rule s v k hears handler).net = (halfway s v k hears handler).net := by
    unfold writeTwo; dsimp only; split <;> rfl
  rw [halfOnly]
  cases hears <;> simp [halfway]

/-- The half is left out where it would change nothing: a write that is no change, of what both have, writes nothing. -/
theorem what_both_have_is_not_written_again (v : Nat) (k : Kind) :
    rule v k .never ⟨some (v, k), some (v, k)⟩ = false := by simp [rule]

/-- Counterexample: to stop where a change waits for .NET that is none for its handlers. The value an object gives itself that it had from above stays away. -/
theorem to_stop_where_a_change_waits_loses_the_value :
    writeTwo (fun _ _ hears _ => hears != .never) ⟨none, none⟩ 5 .current .never .nothing = ⟨some (5, .current), none⟩ := by decide

/-- Counterexample: to write whenever the value changed. What a handler gave is overwritten where it is drawn, and read. -/
theorem to_write_after_every_change_overwrites_the_handler :
    writeTwo (fun _ _ _ _ => true) ⟨none, none⟩ 5 .current .atOnce (.gives 7 .own) = ⟨some (7, .own), some (5, .current)⟩ := by decide

/-- Counterexample: to ask only whether FerroUI's property has one of that kind. Its class gave it one alone, which stays. -/
theorem to_ask_for_the_kind_alone_keeps_what_a_class_gave :
    writeTwo (fun _ k _ s => !isOfKind k s.ferro) ⟨none, some (7, .own)⟩ 5 .own .never .nothing = ⟨some (5, .own), some (7, .own)⟩ := by decide

/-- Counterexample: not to ask what .NET's property has. A handler that takes the value away sees it drawn all the same. -/
theorem not_to_ask_what_net_has_brings_the_value_back :
    writeTwo (fun _ k _ s => !isOfKind k s.ferro) ⟨none, none⟩ 5 .own .atOnce .clears = ⟨none, some (5, .own)⟩ := by decide

end FerroLean.Bindings.DotNet.SecondHalves
