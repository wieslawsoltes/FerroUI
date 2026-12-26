/-!
  # src/FerroUI.CApi :: Texts of values without a kind of their own (`values.rs`)

  `ferro_get_str` writes a length of time as `[-][d.]hh:mm:ss[.fffffff]` (`round_trip_text`), the
  combination of several flags as the names of its members (`flag_names`), and `ferro_set_str`
  reads the points of a shape as pairs of numbers (`points_of`). What is written must be the value:

  1. A length of time, counted in ticks of 100 ns, is taken apart into days, hours, minutes,
     seconds and a rest of seven digits; putting the parts together gives the same ticks, and each
     part fits the digits it is written with.
  2. The flags that are named make up the value when nothing is left, in whatever order the
     members come.
  3. An odd number of coordinates is no list of points.
-/

namespace FerroLean.Src.FerroUICApi.ValueTexts

/-- Ticks of 100 ns in a second (`round_trip_text` in `src/FerroUI.CApi/values.rs`). -/
def ticksPerSecond : Nat := 10000000

/-- Seconds in a day. -/
def secondsPerDay : Nat := 86400

/-- The parts of a length of time as `round_trip_text` writes them. -/
structure TimeParts where
  days : Nat
  hours : Nat
  minutes : Nat
  seconds : Nat
  rest : Nat

/-- Takes ticks apart the way `round_trip_text` does. -/
def partsOf (ticks : Nat) : TimeParts :=
  let seconds := ticks / ticksPerSecond
  { days := seconds / secondsPerDay
    hours := seconds / 3600 % 24
    minutes := seconds / 60 % 60
    seconds := seconds % 60
    rest := ticks % ticksPerSecond }

/-- What a reader of the text makes of its parts. -/
def ticksOf (parts : TimeParts) : Nat :=
  (parts.days * secondsPerDay + parts.hours * 3600 + parts.minutes * 60 + parts.seconds) * ticksPerSecond + parts.rest

/-- `src/FerroUI.CApi/values.rs` (`round_trip_text`): the text of a length of time is the value. -/
theorem capi_time_text_round_trips (ticks : Nat) : ticksOf (partsOf ticks) = ticks := by
  simp only [ticksOf, partsOf, ticksPerSecond, secondsPerDay]
  omega

/-- Each part fits the digits it is written with: two for hours, minutes and seconds, seven for the
    rest, and the day part is left out exactly below a day. -/
theorem capi_time_text_parts_fit (ticks : Nat) :
    (partsOf ticks).hours < 24 ∧ (partsOf ticks).minutes < 60 ∧ (partsOf ticks).seconds < 60 ∧
    (partsOf ticks).rest < 10 ^ 7 ∧
    ((partsOf ticks).days = 0 ↔ ticks / ticksPerSecond < secondsPerDay) := by
  simp only [partsOf, ticksPerSecond, secondsPerDay]
  omega

/-- The loop of `flag_names`: a member that is contained in what is left is taken out of it and
    named. Returns what is left and the union of the named members. -/
def nameFlags (w : Nat) : List (BitVec w) → BitVec w → BitVec w → BitVec w × BitVec w
  | [], left, named => (left, named)
  | m :: rest, left, named =>
    if left &&& m = m then nameFlags w rest (left &&& ~~~m) (named ||| m)
    else nameFlags w rest left named

/-- Taking a contained member out and naming it loses nothing. -/
theorem take_out_keeps_union {w : Nat} (left m named : BitVec w) (contained : left &&& m = m) :
    (left &&& ~~~m) ||| (named ||| m) = left ||| named := by
  ext i hi
  have h := congrArg (fun v : BitVec w => v[i]) contained
  simp only [BitVec.getElem_and] at h
  simp only [BitVec.getElem_or, BitVec.getElem_and, BitVec.getElem_not]
  cases hl : left[i] <;> cases hm : m[i] <;> cases hn : named[i] <;> simp_all

/-- What is left together with what is named is what there was. -/
theorem name_flags_keeps_union {w : Nat} (members : List (BitVec w)) (left named : BitVec w) :
    (nameFlags w members left named).1 ||| (nameFlags w members left named).2 = left ||| named := by
  induction members generalizing left named with
  | nil => rfl
  | cons m rest ih =>
    unfold nameFlags
    split
    · rename_i contained
      rw [ih, take_out_keeps_union left m named contained]
    · exact ih left named

/-- `src/FerroUI.CApi/values.rs` (`flag_names`): when nothing is left, the named members make up
    the value, whatever the members are and in whatever order they come. -/
theorem capi_flag_names_make_up_the_value {w : Nat} (members : List (BitVec w)) (value : BitVec w)
    (nothingLeft : (nameFlags w members value 0#w).1 = 0#w) :
    (nameFlags w members value 0#w).2 = value := by
  have h := name_flags_keeps_union members value 0#w
  rw [nothingLeft] at h
  simpa using h

/-- Whether `points_of` takes a list of so many numbers: pairs without a remainder. -/
def isListOfPoints (numbers : Nat) : Bool := numbers % 2 == 0

/-- `src/FerroUI.CApi/values.rs` (`points_of`): two numbers for each point, and an odd one refuses
    the text. -/
theorem capi_points_are_pairs (points : Nat) :
    isListOfPoints (2 * points) = true ∧ 2 * points / 2 = points ∧ isListOfPoints (2 * points + 1) = false := by
  refine ⟨?_, by omega, ?_⟩ <;> simp [isListOfPoints] <;> omega

end FerroLean.Src.FerroUICApi.ValueTexts
