/-!
  # src/iOS/FerroUI.iOS :: `ios_platform_picker.rs` (#1854)

  The pickers of UIKit: a date as midnight GMT of its day in seconds since 1970 and back, a time
  of day as whole minutes past midnight of 2001-01-01 (the reference date of Foundation) and back,
  the minute interval of the wheels (the largest divisor of 60 not above the increment), the
  calendars, locales and first weekdays of Foundation, the row an item wheel starts on and the row
  it settles on (an enabled one), and the session that reports one value, the shown one only when
  it changed.
-/

namespace FerroLean.Src.IOS.FerroUI.IOS.PlatformPickerP17

/-- `DateTime` ticks per second and per day, and at the Unix epoch (day 719162). -/
def ticksPerSecond : Int := 10000000
def ticksPerDay : Int := 864000000000
def unixEpochTicks : Int := 621355968000000000

/-- `date_to_seconds` of the day number `d` (days since 0001-01-01); the difference is a whole
    number of seconds, so the truncating division of Rust is exact. -/
def dateToSeconds (d : Int) : Int := (d * ticksPerDay - unixEpochTicks) / ticksPerSecond

/-- `seconds_to_date`: the floor of the days, as ticks, read back as the day of a `DateTime`. -/
def secondsToDay (s : Int) : Int :=
  ((s / 86400) * 86400 * ticksPerSecond + unixEpochTicks) / ticksPerDay

/-- `ios_platform_picker.rs` (L80-L96): the epoch is day 719162; every second of the day a date
    picker in GMT shows for a date reads back as that date, so a date round-trips. -/
theorem date_seconds_roundtrip (d r : Int) (h0 : 0 ≤ r) (h1 : r < 86400) :
    unixEpochTicks = 719162 * ticksPerDay ∧
    secondsToDay (dateToSeconds d + r) = d ∧ secondsToDay (dateToSeconds d) = d ∧
    dateToSeconds 719162 = 0 ∧ secondsToDay (-1) = 719161 := by
  unfold secondsToDay dateToSeconds ticksPerDay ticksPerSecond unixEpochTicks
  refine ⟨by decide, by omega, by omega, by decide, by decide⟩

/-- The reference day of the time wheels: 2001-01-01 in seconds since 1970. -/
def timeReference : Int := 978307200

/-- `time_to_seconds` of a time of `m` whole minutes (the rounding happens before). -/
def timeToSeconds (m : Int) : Int := timeReference + (m * 60) % 86400

/-- `seconds_to_time`: the whole minutes of the time of day. -/
def secondsToTime (s : Int) : Int := (s % 86400) / 60

/-- `ios_platform_picker.rs` (L98-L110): the reference is midnight of day 11323 after 1970; every
    time lies on that day and reads back as its minutes of the day, also a negative time or one
    past midnight. -/
theorem time_seconds_roundtrip (m : Int) :
    timeReference = 11323 * 86400 ∧ timeToSeconds m / 86400 = 11323 ∧
    secondsToTime (timeToSeconds m) = m % 1440 ∧ secondsToTime (timeToSeconds (-30)) = 1410 := by
  unfold secondsToTime timeToSeconds timeReference
  refine ⟨by decide, by omega, by omega, by decide⟩

/-- The divisors of 60 that `UIDatePicker.minuteInterval` takes. -/
def divisors : List Nat := [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30]

/-- `minute_interval`: the largest divisor not above the increment (at least 1). -/
def minuteInterval (inc : Nat) : Nat := (divisors.reverse.find? (· ≤ max inc 1)).getD 1

theorem divisors_of_60 : ∀ d ∈ divisors, 60 % d = 0 ∧ d ≤ 30 := by decide

theorem minute_interval_large (i : Nat) (h : 30 ≤ i) : minuteInterval i = 30 := by
  have : 30 ≤ max i 1 := by omega
  simp [minuteInterval, divisors, List.find?, this]

theorem minute_interval_small :
    (List.range 30).all (fun i => divisors.all (fun d => !(d ≤ max i 1) || d ≤ minuteInterval i))
      = true := by rfl

/-- `ios_platform_picker.rs` (L112-L119): the interval is a divisor of 60 of at most 30, not above
    the increment (1 for 0), and no divisor of 60 that the increment allows is larger. -/
theorem minute_interval_largest_divisor (i d : Nat) (hd : d ∈ divisors) (h : d ≤ max i 1) :
    minuteInterval i ∈ divisors ∧ 60 % minuteInterval i = 0 ∧ minuteInterval i ≤ max i 1 ∧
    d ≤ minuteInterval i ∧
    minuteInterval 7 = 6 ∧ minuteInterval 45 = 30 ∧ minuteInterval 0 = 1 := by
  have mem : minuteInterval i ∈ divisors ∧ minuteInterval i ≤ max i 1 := by
    unfold minuteInterval
    cases hf : divisors.reverse.find? (· ≤ max i 1) with
    | none => exact ⟨by decide, by simp; omega⟩
    | some a =>
      refine ⟨List.mem_reverse.mp (List.mem_of_find?_eq_some hf), ?_⟩
      simpa using List.find?_some hf
  refine ⟨mem.1, (divisors_of_60 _ mem.1).1, mem.2, ?_, by decide, by decide, by decide⟩
  by_cases hi : 30 ≤ i
  · rw [minute_interval_large i hi]; exact (divisors_of_60 d hd).2
  · have hs := minute_interval_small
    rw [List.all_eq_true] at hs
    have hr := hs i (List.mem_range.mpr (by omega))
    rw [List.all_eq_true] at hr
    have := hr d hd
    simp [h] at this; exact this

/-- `calendar_identifier`. -/
def calendarIdentifier (windows : String) : String :=
  match windows with
  | "HebrewCalendar" => "hebrew"
  | "HijriCalendar" => "islamic-civil"
  | "UmAlQuraCalendar" => "islamic-umalqura"
  | "JapaneseCalendar" => "japanese"
  | "PersianCalendar" => "persian"
  | "TaiwanCalendar" => "roc"
  | "ThaiCalendar" => "buddhist"
  | "ChineseLunarCalendar" => "chinese"
  | "KoreanLunarCalendar" => "dangi"
  | _ => "gregorian"

/-- `locale_identifier` on characters: `-` becomes `_`, an empty name is `en_US_POSIX`, and the
    hour cycle is appended when asked for. -/
def localeIdentifier (name : List Char) (h24 : Option Bool) : List Char :=
  (if name = [] then "en_US_POSIX".toList else name.map (fun c => if c = '-' then '_' else c)) ++
  (match h24 with
   | some true => "@hours=h23".toList
   | some false => "@hours=h12".toList
   | none => [])

/-- `first_weekday` of `DayOfWeek` 0 (Sunday) to 6. -/
def firstWeekday (day : Nat) : Nat := day + 1

/-- `ios_platform_picker.rs` (L121-L155): the nine calendars of Windows map to nine distinct
    calendars of Foundation and any other to the Gregorian one; a culture name keeps no `-`; the
    weekdays are 1 (Sunday) to 7. -/
theorem calendars_locales_weekdays (name : List Char) (c : Char) (hn : name ≠ [])
    (hc : c ∈ localeIdentifier name none) :
    (["HebrewCalendar", "HijriCalendar", "UmAlQuraCalendar", "JapaneseCalendar",
      "PersianCalendar", "TaiwanCalendar", "ThaiCalendar", "ChineseLunarCalendar",
      "KoreanLunarCalendar", "GregorianCalendar"].map calendarIdentifier).Nodup ∧
    calendarIdentifier "JulianCalendar" = "gregorian" ∧
    c ≠ '-' ∧
    localeIdentifier "en-US".toList (some true) = "en_US@hours=h23".toList ∧
    localeIdentifier [] none = "en_US_POSIX".toList ∧
    (List.range 7).map firstWeekday = [1, 2, 3, 4, 5, 6, 7] := by
  refine ⟨by decide, rfl, ?_, by decide, rfl, rfl⟩
  simp only [localeIdentifier, hn, if_false, List.append_nil, List.mem_map] at hc
  obtain ⟨x, _, hx⟩ := hc
  intro hd; subst hd
  split at hx <;> simp_all

/-- Whether row `i` of the wheel holds an item that can be picked. -/
def ok (en : List Bool) (i : Nat) : Bool := en[i]? == some true

/-- `initial_row`: the selection when it is in the list, else the first enabled item, else 0. -/
def initialRow (en : List Bool) (sel : Option Nat) : Nat :=
  match sel.filter (· < en.length) with
  | some i => i
  | none => (en.findIdx? id).getD 0

/-- The search of `settle_row` over the distances, the row above first. -/
def near (en : List Bool) (row : Nat) : List Nat → Option Nat
  | [] => none
  | d :: ds =>
    if d ≤ row ∧ ok en (row - d) then some (row - d)
    else if ok en (row + d) then some (row + d) else near en row ds

/-- `settle_row`. -/
def settleRow (en : List Bool) (row : Nat) (prev : Option Nat) : Option Nat :=
  if ok en row then some row else
  match prev with
  | some p => if ok en p then some p else near en row (List.range' 1 (en.length - 1))
  | none => near en row (List.range' 1 (en.length - 1))

theorem near_ok (en : List Bool) (row r : Nat) (ds : List Nat) (h : near en row ds = some r) :
    ok en r = true := by
  induction ds with
  | nil => cases h
  | cons d ds ih =>
    simp only [near] at h
    split at h
    · rename_i hc; cases h; exact hc.2
    · split at h
      · rename_i hc; cases h; exact hc
      · exact ih h

/-- `ios_platform_picker.rs` (L169-L194): a wheel settles only on an item that can be picked: the
    row itself when it can, else the last good row, else the nearest (the one above first); the
    first row is the selection when in the list, else the first enabled item. -/
theorem item_wheel_settles_on_enabled (en : List Bool) (row r : Nat) (prev : Option Nat)
    (h : settleRow en row prev = some r) :
    ok en r = true ∧
    settleRow [false, true, false, true] 2 none = some 1 ∧
    settleRow [false, true, false, true] 2 (some 3) = some 3 ∧
    settleRow [false, false] 0 none = none ∧
    initialRow [false, true, true] (some 2) = 2 ∧ initialRow [false, true, true] (some 7) = 1 ∧
    initialRow [false, false] none = 0 := by
  refine ⟨?_, by decide, by decide, by decide, rfl, rfl, rfl⟩
  unfold settleRow at h
  split at h
  · rename_i hc; cases h; exact hc
  · split at h
    · split at h
      · rename_i hc; cases h; exact hc
      · exact near_ok _ _ _ _ h
    · exact near_ok _ _ _ _ h

/-- A session: the `completed` not yet run, and what it reported. -/
structure Session where
  pending : Bool
  reported : List (Option Nat)
  deriving DecidableEq, Repr

/-- `Session::finish`: reports once. -/
def finish (s : Session) (v : Option Nat) : Session :=
  if s.pending then ⟨false, s.reported ++ [v]⟩ else s

/-- `current` of the time wheels and the item wheel: the shown value only when it differs from
    the one shown first. -/
def current (initial shown : Nat) : Option Nat := if shown = initial then none else some shown

/-- `Session::close`: the user closed the picker; it reports what it shows, if changed. -/
def close (s : Session) (initial shown : Nat) : Session := finish s (current initial shown)

theorem finished_stays (vs : List (Option Nat)) (r : List (Option Nat)) :
    vs.foldl finish ⟨false, r⟩ = ⟨false, r⟩ := by
  induction vs with
  | nil => rfl
  | cons v vs ih => simpa [finish] using ih

/-- `ios_platform_picker.rs` (L259-L277, L666-L672, L757-L762): a session reports one value, the
    first; a wheel closed on the value it showed first reports nothing (`None`), one moved reports
    its value. -/
theorem session_reports_once (v : Option Nat) (vs : List (Option Nat)) (i s : Nat) (hs : s ≠ i) :
    (vs.foldl finish (finish ⟨true, []⟩ v)).reported = [v] ∧
    (close ⟨true, []⟩ i i).reported = [none] ∧
    (close ⟨true, []⟩ i s).reported = [some s] := by
  refine ⟨?_, by simp [close, current, finish], by simp [close, current, finish, hs]⟩
  simp only [finish, ↓reduceIte]
  rw [finished_stays]; rfl

end FerroLean.Src.IOS.FerroUI.IOS.PlatformPickerP17
