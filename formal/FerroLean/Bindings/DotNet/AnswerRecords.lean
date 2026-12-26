/-!
  # FerroLean.Bindings.DotNet.AnswerRecords

  A change told with the answer of the write that made it, in place of a callback (`tell` in `native/src/store.rs`).

  A write of .NET is a list of acts: something .NET can read becomes another value, FerroUI lets go of what .NET cannot see
  (its copies of a value), and .NET is told an event. With a callback the handler runs in the middle of the list. With the
  answer the event waits, and the handler runs when the write is over.

  A handler is any function of what .NET can read: it sees no more, and does what it likes, a write of its own too. The rule of
  the code is `mayWait`: between the event and the next one, or the end, nothing changes that .NET can read. An event that
  waits is told before the next one. Then every handler sees the same values in the same order, and leaves the same state.
  Without the rule it does not (`a_value_after_the_event_is_seen`).

  A value .NET gives two properties (`ferro_avalonia_slot_write_both`) is such a list as well: with a callback .NET gave the second
  property its value there and ran its handlers after that, so in both ways the acts of the second one come before the event.
-/

namespace FerroLean.Bindings.DotNet.AnswerRecords

abbrev Values := Nat → Nat

inductive Act where
  | set (key value : Nat)
  | free (count : Nat)
  | tell (event : Nat)

structure State where
  seen : Values := fun _ => 0
  /-- What FerroUI holds, which no handler can read. -/
  held : Int := 0
  /-- The events with what their handlers saw, the last one first. -/
  log : List (Nat × Values) := []

/-- What the code of an application does with an event: from what it sees, to what there is after it. -/
abbrev Handler := Nat → Values → Values × Int

def put (f : Values) (k v : Nat) : Values := fun x => if x = k then v else f x

def handle (h : Handler) (e : Nat) (s : State) : State :=
  { seen := (h e s.seen).1, held := s.held + (h e s.seen).2, log := (e, s.seen) :: s.log }

/-- Each event with a callback. -/
def direct (h : Handler) : List Act → State → State
  | [], s => s
  | .set k v :: rest, s => direct h rest { s with seen := put s.seen k v }
  | .free n :: rest, s => direct h rest { s with held := s.held - n }
  | .tell e :: rest, s => direct h rest (handle h e s)

/-- Whether an event may wait before these acts. -/
def mayWait : List Act → Bool
  | [] => true
  | .set _ _ :: _ => false
  | .free _ :: rest => mayWait rest
  | .tell _ :: _ => true

def settle (h : Handler) (s : State) : Option Nat → State
  | none => s
  | some e => handle h e s

/-- An event waits where `rule` says so, until the next one or the end of the write. -/
def answered (rule : List Act → Bool) (h : Handler) : List Act → State → Option Nat → State
  | [], s, w => settle h s w
  | .set k v :: rest, s, w => answered rule h rest { s with seen := put s.seen k v } w
  | .free n :: rest, s, w => answered rule h rest { s with held := s.held - n } w
  | .tell e :: rest, s, w =>
    if rule rest then answered rule h rest (settle h s w) (some e) else answered rule h rest (handle h e (settle h s w)) none

theorem waiting_is_no_difference (h : Handler) (acts : List Act) (s : State) (w : Option Nat)
    (ok : w.isSome → mayWait acts = true) : answered mayWait h acts s w = direct h acts (settle h s w) := by
  induction acts generalizing s w with
  | nil => rfl
  | cons a rest ih =>
    cases a with
    | set k v =>
      cases w with
      | none => exact ih _ none (by simp)
      | some e => simp [mayWait] at ok
    | free n =>
      cases w with
      | none => exact ih _ none (by simp)
      | some e =>
        have rests : mayWait rest = true := ok rfl
        have same : settle h { s with held := s.held - (n : Int) } (some e) = { settle h s (some e) with held := (settle h s (some e)).held - (n : Int) } := by
          simp only [settle, handle, State.mk.injEq, and_true, true_and]; omega
        simp only [answered, direct]
        rw [ih _ (some e) (fun _ => rests), same]
    | tell e =>
      simp only [answered, direct]
      split
      · rename_i rests; exact ih _ (some e) (fun _ => rests)
      · exact ih _ none (by simp)

/-- A write that answers with its event leaves what one with callbacks leaves: every handler saw the same, in the same order. -/
theorem an_answer_is_a_callback (h : Handler) (acts : List Act) (s : State) : answered mayWait h acts s none = direct h acts s :=
  waiting_is_no_difference h acts s none (by simp)

/-- The callbacks of a write: an event that waits is told with one when the next event comes. -/
def callbacks : List Act → Bool → Nat
  | [], _ => 0
  | .tell _ :: rest, waits => waits.toNat + if mayWait rest then callbacks rest true else 1 + callbacks rest false
  | _ :: rest, waits => callbacks rest waits

/-- The write of one value, whatever the second property does before its event with none of its own. -/
theorem a_write_makes_no_callback (values : List (Nat × Nat)) (e n : Nat) : callbacks (values.map (fun v => .set v.1 v.2) ++ [.tell e, .free n]) false = 0 := by
  induction values with
  | nil => rfl
  | cons v rest ih => simpa [callbacks] using ih

/-- A handler that does nothing. -/
def looks : Handler := fun _ seen => (seen, 0)

/-- Where a value changes after the event, a handler that ran at the end would see it too early. -/
theorem a_value_after_the_event_is_seen :
    ((answered (fun _ => true) looks [.set 0 1, .tell 7, .set 0 2] {} none).log.map (fun one => one.2 0) = [2])
      ∧ (direct looks [.set 0 1, .tell 7, .set 0 2] {}).log.map (fun one => one.2 0) = [1]
      ∧ (answered mayWait looks [.set 0 1, .tell 7, .set 0 2] {} none).log.map (fun one => one.2 0) = [1] := by
  refine ⟨rfl, rfl, rfl⟩

theorem one_after_the_other (h : Handler) (acts rest : List Act) (s : State) : direct h (acts ++ rest) s = direct h rest (direct h acts s) := by
  induction acts generalizing s with
  | nil => rfl
  | cons a more ih => cases a <;> simp [direct, ih]

/-- Who listens to a property is told after its handlers in FerroUI (`after_handlers`), and sees all they did, whatever that is. Told before them it does
not: `a_value_after_the_event_is_seen`. -/
theorem who_listens_finds_done_what_the_handlers_do (h : Handler) (acts : List Act) (e : Nat) (s : State) :
    (direct h (acts ++ [.tell e]) s).log.head? = some (e, (direct h acts s).seen) := by
  rw [one_after_the_other]; rfl

end FerroLean.Bindings.DotNet.AnswerRecords
