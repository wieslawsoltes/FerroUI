/-!
  # src/Android/FerroUI.Android :: `platform/android_platform_pickers.rs` (#1853)

  The date and time dialogs and the item list of Android: the results `FerroPickers` reports (a
  date packed as `yyyymmdd`), the minutes of a picked time snapped down to the increment, the
  range and the shown date of the date dialog, the hour and minute of the time dialog, the item
  list with its enabled flags, a result of another kind or a disabled item read as a dismissal, and
  the generations that drop the result of an earlier picker.
-/

namespace FerroLean.Src.Android.FerroUIAndroid.PlatformPickers

/-- `PickerResult`. -/
inductive PickerResult
  | dismissed
  | date (year month day : Nat)
  | time (minutes : Int)
  | item (index : Int)
  deriving DecidableEq, Repr

/-- `PickerResult::from_callback` (for a date on or after year 0). -/
def fromCallback (kind : Nat) (number : Nat) (value : Int) : Option PickerResult :=
  match kind with
  | 0 => some .dismissed
  | 1 => some (.date (number / 10000) ((number / 100) % 100) (number % 100))
  | 2 => some (.time value)
  | 3 => some (.item value)
  | _ => none

/-- `android_platform_pickers.rs` (L31-L47): the Java side packs a date as
    `year * 10000 + month * 100 + day`, and the Rust side unpacks the same year, month and day;
    the kinds 0..3 are the dismissal, the date, the time and the item, any other is no result. -/
theorem callback_date_unpacks (y m d k : Nat) (v : Int) (hm : m < 100) (hd : d < 100) (hk : 3 < k) :
    fromCallback 1 (y * 10000 + m * 100 + d) v = some (.date y m d) ∧
    fromCallback 0 0 v = some .dismissed ∧ fromCallback 2 0 v = some (.time v) ∧
    fromCallback 3 0 v = some (.item v) ∧ fromCallback k 0 v = none ∧
    fromCallback 1 20261207 0 = some (.date 2026 12 7) := by
  refine ⟨?_, rfl, rfl, rfl, ?_, by decide⟩
  · simp only [fromCallback, PickerResult.date.injEq, Option.some.injEq]
    refine ⟨by omega, by omega, by omega⟩
  · match k, hk with
    | k + 4, _ => rfl

/-- `picked_time`: whole minutes of a day, snapped down to the increment (clamped to 1..59). -/
def pickedTime (minutes : Int) (increment : Nat) : Option (Int × Int) :=
  if minutes < 0 ∨ 24 * 60 ≤ minutes then none else
  let inc : Int := max 1 (min increment 59)
  some (minutes / 60, minutes % 60 - (minutes % 60) % inc)

theorem snap (x k : Int) (hx : 0 ≤ x) (hk : 0 < k) :
    (x - x % k) % k = 0 ∧ 0 ≤ x - x % k ∧ x - x % k ≤ x ∧ x - (x - x % k) < k := by
  have h1 := Int.emod_nonneg x (Int.ne_of_gt hk)
  have h2 := Int.emod_lt_of_pos x hk
  have h3 := Int.emod_add_mul_ediv x k
  have h4 := Int.ediv_nonneg hx (Int.le_of_lt hk)
  have h5 := Int.mul_nonneg (Int.le_of_lt hk) h4
  refine ⟨?_, by omega, by omega, by omega⟩
  rw [Int.sub_emod, Int.emod_emod_of_dvd _ (Int.dvd_refl _), Int.sub_self, Int.zero_emod]

/-- `android_platform_pickers.rs` (L125-L134): a time of the day gives its hour and a minute that
    is a multiple of the increment, at most the picked one and less than an increment below it;
    a number outside the day gives no time. -/
theorem picked_time_snapped (t : Int) (i : Nat) (h0 : 0 ≤ t) (h1 : t < 1440) :
    ∃ h m, pickedTime t i = some (h, m) ∧ h = t / 60 ∧ 0 ≤ h ∧ h < 24 ∧
      m % (max 1 (min (i : Int) 59)) = 0 ∧ 0 ≤ m ∧ m ≤ t % 60 ∧
      t % 60 - m < max 1 (min (i : Int) 59) ∧
      pickedTime (-1) i = none ∧ pickedTime 1440 i = none ∧
      pickedTime 607 15 = some (10, 0) ∧ pickedTime 607 5 = some (10, 5) := by
  have hk : 0 < max 1 (min (i : Int) 59) := by omega
  have hs := snap (t % 60) _ (Int.emod_nonneg t (by decide)) hk
  refine ⟨t / 60, t % 60 - (t % 60) % (max 1 (min (i : Int) 59)), ?_, rfl, by omega, by omega,
    hs.1, hs.2.1, hs.2.2.1, hs.2.2.2, by simp [pickedTime], by simp [pickedTime], by decide,
    by decide⟩
  simp only [pickedTime]
  simp
  exact ⟨h0, h1⟩

/-- `date_dialog` on dates as day numbers: an empty range shows its minimum only, and the shown
    date is clamped into the range. `none` stands for a calendar other than the Gregorian one. -/
def dateDialog (gregorian : Bool) (date : Nat) (min max : Option Nat) :
    Option (Nat × Option Nat × Option Nat) :=
  if !gregorian then none else
  let (lo, hi) := match min, max with
    | some a, some b => if a > b then (some a, some a) else (some a, some b)
    | a, b => (a, b)
  let d1 := match lo with | some a => Nat.max date a | none => date
  let d2 := match hi with | some b => Nat.min d1 b | none => d1
  some (d2, lo, hi)

/-- `android_platform_pickers.rs` (L203-L227): with a range the dialog shows a date inside it, an
    empty range (minimum after maximum) becomes the minimum alone, a date in range is shown as it
    is, and a calendar the dialog does not show is no dialog. -/
theorem date_dialog_inside_range (d a b : Nat) :
    (∃ e lo hi, dateDialog true d (some a) (some b) = some (e, some lo, some hi) ∧
      lo ≤ e ∧ e ≤ hi ∧ lo = a ∧ (a ≤ b → hi = b) ∧ (b < a → hi = a)) ∧
    (a ≤ d → d ≤ b → dateDialog true d (some a) (some b) = some (d, some a, some b)) ∧
    dateDialog false d (some a) (some b) = none ∧
    dateDialog true d none none = some (d, none, none) := by
  refine ⟨?_, ?_, rfl, rfl⟩
  · by_cases h : a > b
    · refine ⟨Nat.min (Nat.max d a) a, a, a, by simp [dateDialog, h], ?_, ?_, rfl,
        fun h' => by omega, fun _ => rfl⟩
      · simp only [Nat.min_def, Nat.max_def]; repeat' split
        all_goals omega
      · exact Nat.min_le_right _ _
    · refine ⟨Nat.min (Nat.max d a) b, a, b, by simp [dateDialog, h], ?_, ?_, rfl, fun _ => rfl,
        fun h' => by omega⟩
      · simp only [Nat.min_def, Nat.max_def]; repeat' split
        all_goals omega
      · exact Nat.min_le_right _ _
  · intro h1 h2
    have h : ¬ a > b := by omega
    have m : Nat.max d a = d := by simp only [Nat.max_def]; split <;> omega
    have e : Nat.min (Nat.max d a) b = d := by
      rw [m]; simp only [Nat.min_def]; split <;> omega
    simp [dateDialog, h, e]

/-- `time_dialog`: the floor of the minutes, taken modulo a day. -/
def timeDialog (minutes : Int) : Int × Int :=
  let m := minutes % 1440
  (m / 60, m % 60)

/-- `android_platform_pickers.rs` (L229-L233): any time, also a negative one or one past a day,
    shows an hour of 0..23 and a minute of 0..59 that stand for the time of day. -/
theorem time_dialog_hour_minute (t : Int) :
    0 ≤ (timeDialog t).1 ∧ (timeDialog t).1 < 24 ∧ 0 ≤ (timeDialog t).2 ∧ (timeDialog t).2 < 60 ∧
    (timeDialog t).1 * 60 + (timeDialog t).2 = t % 1440 ∧ timeDialog (-30) = (23, 30) := by
  simp only [timeDialog]
  refine ⟨by omega, by omega, by omega, by omega, by omega, by decide⟩

/-- `item_popup`: no popup without items; a '1' or '0' per item; a selection out of range is
    none. -/
def itemPopup (enabled : List Bool) (selected : Option Nat) : Option (List Char × Option Nat) :=
  if enabled.isEmpty then none else
  some (enabled.map (fun e => if e then '1' else '0'), selected.filter (· < enabled.length))

/-- `Pending::complete` for an item: only the index of an enabled item; a result of another kind
    is a dismissal. -/
def completeItem (enabled : List Bool) : PickerResult → Option Nat
  | .item i => if 0 ≤ i ∧ enabled[i.toNat]? = some true then some i.toNat else none
  | _ => none

/-- `android_platform_pickers.rs` (L103-L123, L235-L247): the popup has one flag per item and
    shows a selection only inside the list; the request completes with an enabled item only, and
    a disabled or negative index or a result of another kind completes it as dismissed. -/
theorem item_popup_and_completion (en : List Bool) (r : PickerResult) (n : Nat) :
    (∀ p, itemPopup en (some n) = some p → p.1.length = en.length ∧
      ∀ s, p.2 = some s → s < en.length) ∧
    (completeItem en r = some n → en[n]? = some true) ∧
    itemPopup [] (some 0) = none ∧
    completeItem [true, false] (.item 1) = none ∧ completeItem [true, false] (.item 0) = some 0 ∧
    completeItem [true] (.item (-1)) = none ∧ completeItem [true] (.time 0) = none := by
  refine ⟨?_, ?_, rfl, by decide, by decide, by decide, rfl⟩
  · intro p hp
    simp only [itemPopup] at hp
    split at hp
    · cases hp
    · cases hp
      refine ⟨by simp, fun s hs => ?_⟩
      simp [Option.filter] at hs
      omega
  · intro h
    cases r with
    | item i =>
      simp only [completeItem] at h
      split at h
      · rename_i hc; cases h; exact hc.2
      · cases h
    | _ => cases h

/-- The pickers: the request of the open picker (`none` closed) and the generation. -/
structure Pickers where
  pending : Option Nat
  generation : Nat
  completions : List Nat
  deriving DecidableEq, Repr

/-- `dismiss`: an open picker is numbered past and completed as dismissed (marked 0). -/
def dismiss (p : Pickers) : Pickers :=
  match p.pending with
  | some _ => ⟨none, p.generation + 1, p.completions ++ [0]⟩
  | none => p

/-- `show`: the open one is dismissed, the new one numbered and pending; when the host refuses,
    the number moves on and the request is dropped without its `completed`. -/
def showPicker (p : Pickers) (request : Nat) (hostShows : Bool) : Pickers :=
  let q := dismiss p
  if hostShows then ⟨some request, q.generation + 1, q.completions⟩
  else ⟨none, q.generation + 2, q.completions⟩

/-- `finish`: a result of the current generation completes the pending request, once. -/
def finish (p : Pickers) (generation value : Nat) : Pickers :=
  if generation ≠ p.generation then p else
  match p.pending with
  | some _ => ⟨none, p.generation, p.completions ++ [value]⟩
  | none => p

/-- `android_platform_pickers.rs` (L158-L196, L282-L289): a refused picker is not open and a late
    result of its number completes nothing; a shown picker completes once with the result of its
    own number; a result of an earlier picker is dropped; `dismiss` of a closed picker does
    nothing. -/
theorem generations_drop_stale_results (p : Pickers) (r v w : Nat) :
    (showPicker p r false).pending = none ∧
    finish (showPicker p r false) ((dismiss p).generation + 1) v = showPicker p r false ∧
    (finish (showPicker p r true) (showPicker p r true).generation v).completions =
      (dismiss p).completions ++ [v] ∧
    (finish (finish (showPicker p r true) (showPicker p r true).generation v)
      (showPicker p r true).generation w).completions = (dismiss p).completions ++ [v] ∧
    finish (showPicker p r true) p.generation v = showPicker p r true ∧
    dismiss ⟨none, p.generation, p.completions⟩ = ⟨none, p.generation, p.completions⟩ := by
  refine ⟨rfl, ?_, ?_, ?_, ?_, rfl⟩
  · simp [finish, showPicker]
  · simp [finish, showPicker]
  · simp [finish, showPicker]
  · have : p.generation ≤ (dismiss p).generation := by
      unfold dismiss; split <;> simp
    simp only [finish, showPicker, ↓reduceIte]
    simp [show p.generation ≠ (dismiss p).generation + 1 by omega]

/-- `is_supported` and `is_default`: date, time and item (values 0, 1, 4), by default. -/
def supported (kind : Nat) : Bool := kind == 0 || kind == 1 || kind == 4

/-- `android_platform_pickers.rs` (L249-L257): Android has the date, time and item pickers and
    uses them by default; it has no color (2) or font (3) picker. -/
theorem android_kinds : (List.range 5).map supported = [true, true, false, false, true] := rfl

end FerroLean.Src.Android.FerroUIAndroid.PlatformPickers
