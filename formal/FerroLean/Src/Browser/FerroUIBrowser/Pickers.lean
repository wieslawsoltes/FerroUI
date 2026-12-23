/-!
  # src/Browser/FerroUI.Browser :: the pickers of the page (#1855)

  - `browser_platform_picker.rs`: the values of `<input type=date|time|color>` (`yyyy-mm-dd`,
    `hh:mm`, `#rrggbb`) written and read back, the options of the `<select>` (the enabled items,
    by index), the `step` of a time input, the default of the pickers (asked of the pointer once),
    and the numbers of the shown pickers with the completion of the element's request.
  - `interop/picker_helper.rs`: the default of each kind is the answer of `isCoarsePointer`.
  - `webapp/modules/ferroui/pickers.ts`: `isCoarsePointer` is `false` without `matchMedia`.

  The values are modelled on characters in the shapes the inputs report.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Pickers

/-- Two decimal digits (`{:02}` of a number below 100). -/
def dec2 (n : Nat) : List Char := [Char.ofNat (48 + n / 10), Char.ofNat (48 + n % 10)]

/-- The number of two decimal digits. -/
def parseDec2 : List Char → Option Nat
  | [a, b] => if a.isDigit && b.isDigit then some ((a.toNat - 48) * 10 + (b.toNat - 48)) else none
  | _ => none

theorem dec2_all : (List.range 100).all (fun n => parseDec2 (dec2 n) == some n) = true := by rfl

theorem dec2_roundtrip (n : Nat) (h : n < 100) : parseDec2 (dec2 n) = some n := by
  have := dec2_all
  rw [List.all_eq_true] at this
  simpa using this n (List.mem_range.mpr h)

/-- `format_time`: the floor of the minutes modulo a day as `hh:mm`. -/
def formatTime (minutes : Int) : List Char :=
  let m := (minutes % 1440).toNat
  dec2 (m / 60) ++ [':'] ++ dec2 (m % 60)

/-- `parse_time` of `hh:mm` or `hh:mm:ss`: an hour of 0..23 and a minute of 0..59. -/
def parseTime : List Char → Option Nat
  | [a, b, ':', c, d] | [a, b, ':', c, d, ':', _, _] =>
    match parseDec2 [a, b], parseDec2 [c, d] with
    | some h, some m => if h < 24 ∧ m < 60 then some (h * 60 + m) else none
    | _, _ => none
  | _ => none

/-- `browser_platform_picker.rs` (L49-L61): a time written to a time input reads back as the same
    time of day, also a negative time or one past a day; `24:00` and `12:60` are no time. -/
theorem time_value_roundtrip (t : Int) :
    parseTime (formatTime t) = some (t % 1440).toNat ∧
    parseTime "24:00".toList = none ∧ parseTime "12:60".toList = none ∧
    parseTime "07:05:30".toList = some 425 ∧ formatTime (-1) = "23:59".toList := by
  refine ⟨?_, by decide, by decide, by decide, by decide⟩
  have h1 : (t % 1440).toNat / 60 < 100 := by omega
  have h2 : (t % 1440).toNat % 60 < 100 := by omega
  have e1 := dec2_roundtrip _ h1
  have e2 := dec2_roundtrip _ h2
  revert e1 e2
  generalize hd1 : dec2 ((t % 1440).toNat / 60) = l1
  generalize hd2 : dec2 ((t % 1440).toNat % 60) = l2
  intro e1 e2
  have len1 : l1.length = 2 := by rw [← hd1]; rfl
  have len2 : l2.length = 2 := by rw [← hd2]; rfl
  match l1, l2, len1, len2 with
  | [a, b], [c, d], _, _ =>
    simp only [formatTime, hd1, hd2, List.cons_append, List.nil_append]
    simp only [parseTime, e1, e2]
    have hlt : (t % 1440).toNat / 60 < 24 ∧ (t % 1440).toNat % 60 < 60 := by omega
    simp [hlt]
    omega

/-- `format_date` of a year below 10000: `{:04}` is two pairs of digits. -/
def formatDate (y m d : Nat) : List Char := dec2 (y / 100) ++ dec2 (y % 100) ++ ['-'] ++ dec2 m ++
  ['-'] ++ dec2 d

/-- The days of a month of the Gregorian calendar (`DateTime::try_new`). -/
def daysInMonth (y m : Nat) : Nat :=
  if m = 2 then (if y % 4 = 0 ∧ (y % 100 ≠ 0 ∨ y % 400 = 0) then 29 else 28)
  else if m = 4 ∨ m = 6 ∨ m = 9 ∨ m = 11 then 30 else 31

def validDate (y m d : Nat) : Bool := 1 ≤ y && y ≤ 9999 && 1 ≤ m && m ≤ 12 && 1 ≤ d &&
  d ≤ daysInMonth y m

/-- `parse_date` of `yyyy-mm-dd`: a date `DateTime::try_new` takes. -/
def parseDate : List Char → Option (Nat × Nat × Nat)
  | [y1, y2, y3, y4, '-', m1, m2, '-', d1, d2] =>
    match parseDec2 [y1, y2], parseDec2 [y3, y4], parseDec2 [m1, m2], parseDec2 [d1, d2] with
    | some a, some b, some m, some d =>
      if validDate (a * 100 + b) m d then some (a * 100 + b, m, d) else none
    | _, _, _, _ => none
  | _ => none

/-- `browser_platform_picker.rs` (L35-L47): a valid date written to a date input reads back as
    itself; a day the month does not have is no date. -/
theorem date_value_roundtrip (y m d : Nat) (hv : validDate y m d = true) :
    parseDate (formatDate y m d) = some (y, m, d) ∧
    parseDate "2024-02-29".toList = some (2024, 2, 29) ∧
    parseDate "2026-02-29".toList = none ∧ parseDate "2026-13-01".toList = none := by
  refine ⟨?_, by decide, by decide, by decide⟩
  simp only [validDate, Bool.and_eq_true, decide_eq_true_eq] at hv
  have hy : y / 100 < 100 := by omega
  have hy2 : y % 100 < 100 := by omega
  have hm : m < 100 := by omega
  have hd : d < 100 := by
    have : daysInMonth y m ≤ 31 := by unfold daysInMonth; repeat' split
                                      all_goals omega
    omega
  have e1 := dec2_roundtrip _ hy
  have e2 := dec2_roundtrip _ hy2
  have e3 := dec2_roundtrip _ hm
  have e4 := dec2_roundtrip _ hd
  unfold dec2 at e1 e2 e3 e4
  simp only [formatDate, dec2, List.cons_append, List.nil_append]
  simp only [parseDate, e1, e2, e3, e4]
  have hv' : validDate (y / 100 * 100 + y % 100) m d = true := by
    have : y / 100 * 100 + y % 100 = y := by omega
    rw [this]; simp [validDate]; omega
  simp [hv']
  omega

/-- The digits of `{:02x}`. -/
def hexDigits : List Char := "0123456789abcdef".toList

def hex2 (b : Nat) : List Char := [hexDigits.getD (b / 16) '0', hexDigits.getD (b % 16) '0']

/-- A digit of `u8::from_str_radix(_, 16)`, either case. -/
def hexValue (c : Char) : Option Nat :=
  match hexDigits.idxOf? c with
  | some i => some i
  | none => "0123456789ABCDEF".toList.idxOf? c

def parseHex2 : List Char → Option Nat
  | [h, l] => do let a ← hexValue h; let b ← hexValue l; pure (a * 16 + b)
  | _ => none

theorem hex_digit_all :
    (List.range 16).all (fun d => hexValue (hexDigits.getD d '0') == some d) = true := by rfl

theorem hex2_roundtrip (b : Nat) (h : b < 256) : parseHex2 (hex2 b) = some b := by
  have hd : ∀ d, d < 16 → hexValue (hexDigits.getD d '0') = some d := by
    intro d hd
    have := hex_digit_all
    rw [List.all_eq_true] at this
    simpa using this d (List.mem_range.mpr hd)
  simp only [hex2, parseHex2, hd _ (by omega : b / 16 < 16), hd _ (by omega : b % 16 < 16)]
  show some (b / 16 * 16 + b % 16) = some b
  congr 1; omega

/-- `format_color`: `#rrggbb`, without the alpha. -/
def formatColor (r g b : Nat) : List Char := '#' :: (hex2 r ++ hex2 g ++ hex2 b)

/-- `parse_color`: `#` and six hex digits, with the alpha the input does not change. -/
def parseColor (s : List Char) (alpha : Nat) : Option (Nat × Nat × Nat × Nat) :=
  match s with
  | ['#', r1, r2, g1, g2, b1, b2] =>
    match parseHex2 [r1, r2], parseHex2 [g1, g2], parseHex2 [b1, b2] with
    | some r, some g, some b => some (alpha, r, g, b)
    | _, _, _ => none
  | _ => none

/-- `browser_platform_picker.rs` (L63-L76): a color written to a color input reads back with its
    channels and the alpha of the request; a value without `#`, of another length or with a digit
    that is not hex is no color. -/
theorem color_value_roundtrip (a r g b : Nat) (hr : r < 256) (hg : g < 256) (hb : b < 256) :
    parseColor (formatColor r g b) a = some (a, r, g, b) ∧
    parseColor "#FF8000".toList 7 = some (7, 255, 128, 0) ∧
    parseColor "ff8000".toList 255 = none ∧ parseColor "#fff".toList 255 = none ∧
    parseColor "#gg0000".toList 255 = none := by
  refine ⟨?_, by decide, by decide, by decide, by decide⟩
  have e1 := hex2_roundtrip r hr
  have e2 := hex2_roundtrip g hg
  have e3 := hex2_roundtrip b hb
  unfold hex2 at e1 e2 e3
  simp only [formatColor, hex2, List.cons_append, List.nil_append, parseColor, e1, e2, e3]

/-- `select_options`: the indices of the enabled items. -/
def selectOptions (en : List Bool) : List Nat := (List.range en.length).filter (fun i => en[i]? == some true)

/-- `parse_item`: an index that is an enabled item. -/
def parseItem (v : Nat) (en : List Bool) : Option Nat := if en[v]? = some true then some v else none

/-- The `step` of a time input: the increment in seconds, when above a minute. -/
def stepAttribute (increment : Nat) : Option Nat := if increment > 1 then some (increment * 60) else none

/-- `browser_platform_picker.rs` (L78-L93, L244-L301): the `<select>` offers the enabled items only
    and its value is read back as an enabled item only; the time input steps by the increment in
    seconds, and not at all for one minute. -/
theorem select_options_enabled_only (en : List Bool) (i v : Nat) :
    (i ∈ selectOptions en → en[i]? = some true) ∧
    (parseItem v en = some i → en[i]? = some true) ∧
    selectOptions [true, false, true] = [0, 2] ∧ parseItem 1 [true, false, true] = none ∧
    stepAttribute 15 = some 900 ∧ stepAttribute 1 = none := by
  refine ⟨?_, ?_, rfl, rfl, rfl, rfl⟩
  · intro h
    simp only [selectOptions, List.mem_filter, beq_iff_eq] at h
    exact h.2
  · intro h
    unfold parseItem at h
    split at h
    · rename_i hc; cases h; exact hc
    · cases h

/-- `is_default`: the font has no picker; the others follow the pointer, asked once (the cache). -/
def isDefault (font : Bool) (cache : Option Bool) (pointer : Bool) : Bool × Option Bool :=
  if font then (false, cache) else
  match cache with
  | some c => (c, some c)
  | none => (pointer, some pointer)

/-- `browser_platform_picker.rs` (L207-L224): a browser has no font picker; the other pickers are
    the default on a coarse pointer, and the answer of the first query stays, whatever the
    pointer reports later. -/
theorem default_asked_once (p q : Bool) (c : Option Bool) :
    (isDefault true c p).1 = false ∧ (isDefault false none p).1 = p ∧
    (isDefault false (isDefault false none p).2 q).1 = p := by
  refine ⟨rfl, rfl, rfl⟩

/-- The open picker: its number. `closed n` takes it back only when it is the picker `n`. -/
def closed (opened : Option Nat) (n : Nat) : Option Nat := if opened = some n then none else opened

/-- The next number, `wrapping_add(1)` of a `u64`. -/
def nextNumber (last : Nat) : Nat := (last + 1) % 2 ^ 64

/-- The value `completed` gets when the element's request completes. -/
def completedValue (committed : Bool) (lastChange : Option Nat) : Option Nat :=
  if committed then lastChange else none

/-- `browser_platform_picker.rs` (L155-L204): the closing of an earlier picker leaves the open one;
    a shown picker gets a number other than the last; a committed request gives the value of the
    last `change` and any other ending gives `None`. -/
theorem picker_numbers_and_completion (n m : Nat) (v : Option Nat) (h : n ≠ m) (hl : m < 2 ^ 64) :
    closed (some n) m = some n ∧ closed (some n) n = none ∧ nextNumber m ≠ m ∧
    completedValue true v = v ∧ completedValue false v = none := by
  refine ⟨by simp [closed, h], by simp [closed], ?_, rfl, rfl⟩
  unfold nextNumber
  by_cases hm : m + 1 < 2 ^ 64
  · rw [Nat.mod_eq_of_lt hm]; omega
  · have : m + 1 = 2 ^ 64 := by omega
    rw [this, Nat.mod_self]; omega

/-- `PickerHelper.isCoarsePointer` of `pickers.ts`. -/
def isCoarsePointer (hasMatchMedia queryMatches : Bool) : Bool := hasMatchMedia && queryMatches

/-- `pickers.ts` (L5-L9): without `matchMedia` the pointer is not coarse, so the controls keep
    their drawn flyouts; otherwise it is what `(pointer: coarse)` matches. -/
theorem ts_coarse_pointer (m : Bool) :
    isCoarsePointer false m = false ∧ isCoarsePointer true m = m := ⟨rfl, rfl⟩

/-- The default of a kind through the binding of `picker_helper.rs` (the first query). -/
def defaultThroughHelper (font hasMatchMedia queryMatches : Bool) : Bool :=
  (isDefault font none (isCoarsePointer hasMatchMedia queryMatches)).1

/-- `interop/picker_helper.rs` (L6-L12): the pickers of the page are the default for a date, a
    time, a color and an item exactly on a coarse pointer, and never for a font. -/
theorem helper_default_is_coarse_pointer (f h m : Bool) :
    (defaultThroughHelper f h m = true ↔ (f = false ∧ h = true ∧ m = true)) := by
  cases f <;> cases h <;> cases m <;> decide

end FerroLean.Src.Browser.FerroUIBrowser.Pickers
