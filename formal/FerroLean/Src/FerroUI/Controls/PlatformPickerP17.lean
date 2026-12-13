/-!
  # src/FerroUI.Controls :: the pickers of the platform in the picker controls (#1852)

  - `platform_picker.rs`: the choice of `PlatformPicker.UseSystemPicker` (`Some(false)` never,
    `Some(true)` wherever the platform has the picker, `None` as the platform says), the radio
    items of one group a `MenuFlyout` gives the item picker, and the completion that checks the
    picked item only.
  - `combo_box.rs`: an editable box, an item without a text and an empty list keep the popup.
  - `date_time_pickers/time_picker.rs`: the minute step the picker gets is clamped to 1..59.
  - `date_time_pickers/date_picker.rs`: a picked date keeps the time of day of the selected one.
  - `calendar_date_picker/calendar_date_picker.rs`: blackout dates keep the calendar; a closing
    picker raises `CalendarClosed` once and sets a date only when one was picked.
-/

namespace FerroLean.Src.FerroUI.Controls.PlatformPickerP17

/-- `PlatformPicker::uses`: the platform has the picker and the choice (or, without one, the
    platform) says to use it. -/
def uses (supported isDefault : Bool) (choice : Option Bool) : Bool :=
  supported && choice.getD isDefault

/-- `get_system_picker`: `Some(false)` asks nothing of the platform. -/
def systemPicker (hasPlatform supported isDefault : Bool) (choice : Option Bool) : Bool :=
  if choice = some false then false else hasPlatform && uses supported isDefault choice

/-- `platform_picker.rs` (L58-L91): the picker of the platform is used exactly when the top level
    has pickers, has this kind, and the choice is `Some(true)` or, being `None`, the platform makes
    it the default; `Some(false)` and an unsupported kind always keep the drawn flyout. -/
theorem system_picker_choice (p s d : Bool) (c : Option Bool) :
    (systemPicker p s d c = true ↔
      (p = true ∧ s = true ∧ (c = some true ∨ (c = none ∧ d = true)))) ∧
    systemPicker p s d (some false) = false ∧ systemPicker p false d c = false ∧
    systemPicker true true false none = false ∧ systemPicker true true false (some true) = true := by
  refine ⟨?_, by simp [systemPicker], ?_, rfl, rfl⟩
  · cases p <;> cases s <;> cases d <;> rcases c with _ | _ | _ <;> simp [systemPicker, uses]
  · cases p <;> cases d <;> rcases c with _ | _ | _ <;> simp [systemPicker, uses]

/-- An entry of the items of a `MenuFlyout`. -/
structure MenuEntry where
  control : Bool
  separator : Bool
  visible : Bool
  menuItem : Bool
  radio : Bool
  subMenu : Bool
  text : Option Nat
  enabled : Bool
  canExecute : Bool
  group : Nat
  checked : Bool
  deriving DecidableEq, Repr

/-- An item of the request: its text, whether it can be picked, its group, whether checked. -/
structure Entry where
  text : Nat
  enabled : Bool
  group : Nat
  checked : Bool
  deriving DecidableEq, Repr

/-- The loop of `try_pick_menu_item`: a separator or a hidden control is skipped; anything that
    is not a radio menu item without a submenu and with a text refuses the whole menu. -/
def collect : List MenuEntry → Option (List Entry)
  | [] => some []
  | e :: es =>
    if !e.control then none
    else if e.separator || !e.visible then collect es
    else if !e.menuItem || !e.radio || e.subMenu then none
    else match e.text with
      | none => none
      | some t => (collect es).map (⟨t, e.enabled && e.canExecute, e.group, e.checked⟩ :: ·)

/-- The request of a menu: no item template, at least one item, one group; the first checked
    item is the selection. -/
def menuRequest (template : Bool) (es : List MenuEntry) : Option (List Entry × Option Nat) :=
  if template then none else
  match collect es with
  | some (f :: rest) =>
    if (f :: rest).all (·.group == f.group) then
      some (f :: rest, (f :: rest).findIdx? (·.checked))
    else none
  | _ => none

/-- A visible radio item of the group `g`. -/
def radio (t g : Nat) (checked : Bool) : MenuEntry :=
  ⟨true, false, true, true, true, false, some t, true, true, g, checked⟩

def separator : MenuEntry := ⟨true, true, true, false, false, false, none, true, true, 0, false⟩

theorem collect_refuses_plain_item (es : List MenuEntry) (e : MenuEntry) (he : e ∈ es)
    (hc : e.control = true) (hs : e.separator = false) (hv : e.visible = true)
    (hr : e.radio = false) : collect es = none := by
  induction es with
  | nil => cases he
  | cons x xs ih =>
    rcases List.mem_cons.mp he with h | h
    · subst h; simp [collect, hc, hs, hv, hr]
    · have := ih h
      unfold collect
      split
      · rfl
      · split
        · exact this
        · split
          · rfl
          · split
            · rfl
            · simp [this]

/-- `platform_picker.rs` (L187-L221): a visible control that is not a radio item refuses the menu
    (the drawn menu opens), separators are skipped, two groups refuse it, an item template refuses
    it, the first checked item is the selection, and an item that cannot execute is disabled. -/
theorem menu_request_radio_items_of_one_group (es : List MenuEntry) (e : MenuEntry)
    (he : e ∈ es) (hc : e.control = true) (hs : e.separator = false) (hv : e.visible = true)
    (hr : e.radio = false) (t : Bool) :
    menuRequest t es = none ∧
    menuRequest false [radio 1 0 false, separator, radio 2 0 true] =
      some ([⟨1, true, 0, false⟩, ⟨2, true, 0, true⟩], some 1) ∧
    menuRequest false [radio 1 0 false, radio 2 7 true] = none ∧
    menuRequest true [radio 1 0 false] = none ∧
    menuRequest false [separator] = none ∧
    menuRequest false [{ radio 1 0 true with canExecute := false }] =
      some ([⟨1, false, 0, true⟩], some 0) := by
  refine ⟨?_, by decide, by decide, by decide, by decide, by decide⟩
  unfold menuRequest
  rw [collect_refuses_plain_item es e he hc hs hv hr]
  cases t <;> rfl

/-- The `completed` of the item picker: the picked item is checked and every other unchecked. -/
def completeMenu (checked : List Bool) : Option Nat → List Bool
  | some i => if i < checked.length then (List.range checked.length).map (· == i) else checked
  | none => checked

/-- `platform_picker.rs` (L222-L239): after a pick exactly the picked item is checked, as a click
    on a radio item does; a dismissal changes nothing. -/
theorem menu_completion_checks_picked_only (c : List Bool) (i j : Nat) (hi : i < c.length)
    (hj : j < c.length) :
    (completeMenu c (some i)).length = c.length ∧
    (completeMenu c (some i))[j]? = some (j == i) ∧
    completeMenu c none = c := by
  refine ⟨by simp [completeMenu, hi], ?_, rfl⟩
  simp [completeMenu, hi, hj]

/-- `ComboBox::try_show_platform_picker`: the texts of the items, the selection (`-1` none). -/
def comboRequest (editable hasPicker : Bool) (texts : List (Option Nat)) (selected : Int) :
    Option (List Nat × Option Nat) :=
  if editable || !hasPicker then none else
  match texts.mapM id with
  | none => none
  | some [] => none
  | some ts => some (ts, if selected < 0 then none else some selected.toNat)

/-- `combo_box.rs` (L976-L1020): an editable box and a box without the picker keep the popup; an
    item only a template can present, or no item at all, keeps it too; `SelectedIndex` -1 shows no
    selection. -/
theorem combo_request_needs_texts (ts : List (Option Nat)) (s : Int) (h : none ∈ ts) (p : Bool) :
    comboRequest true p ts s = none ∧ comboRequest false false ts s = none ∧
    comboRequest false true ts s = none ∧ comboRequest false true [] s = none ∧
    comboRequest false true [some 4, some 5] (-1) = some ([4, 5], none) ∧
    comboRequest false true [some 4, some 5] 1 = some ([4, 5], some 1) := by
  have hm : ts.mapM id = none := by
    induction ts with
    | nil => cases h
    | cons x xs ih =>
      rcases List.mem_cons.mp h with hx | hx
      · subst hx; rfl
      · cases x <;> simp [List.mapM_cons, ih hx]
  refine ⟨by simp [comboRequest], by simp [comboRequest], ?_, by simp [comboRequest], rfl, rfl⟩
  simp [comboRequest, hm]

/-- `minute_increment.clamp(1, 59)` of `TimePicker::try_show_platform_picker`. -/
def minuteStep (m : Int) : Int := max 1 (min m 59)

/-- `date_time_pickers/time_picker.rs` (L591-L610): the step the platform gets lies in 1..59 and
    is the increment of the control when that is one already. -/
theorem time_picker_minute_step_clamped (m : Int) :
    1 ≤ minuteStep m ∧ minuteStep m ≤ 59 ∧ (1 ≤ m → m ≤ 59 → minuteStep m = m) ∧
    minuteStep 0 = 1 ∧ minuteStep 75 = 59 := by
  unfold minuteStep
  refine ⟨by omega, by omega, fun h1 h2 => by omega, by decide, by decide⟩

/-- Ticks of a day. -/
def ticksPerDay : Nat := 864000000000

/-- `date.date().add(current.time_of_day())`: the picked day with the time of the selection. -/
def pickedTicks (day timeOfDay : Nat) : Nat := day * ticksPerDay + timeOfDay

/-- Whether `DatePicker::try_show_platform_picker` asks the platform: the picker is to be used and
    the day, the month and the year are all shown. -/
def dateUsesPlatform (hasPicker dayVisible monthVisible yearVisible : Bool) : Bool :=
  hasPicker && dayVisible && monthVisible && yearVisible

/-- The range of the request: 1 January of `MinYear` to 31 December of `MaxYear`. -/
def dateRange (minYear maxYear : Nat) : (Nat × Nat × Nat) × (Nat × Nat × Nat) :=
  ((minYear, 1, 1), (maxYear, 12, 31))

/-- `date_time_pickers/date_picker.rs` (L597-L620): the picked date is the picked day and keeps the
    time of day of the selected date; the range is 1 January of `MinYear` to 31 December of
    `MaxYear`; a picker that hides the day, the month or the year keeps the drawn picker. -/
theorem date_picker_keeps_time_of_day (day t : Nat) (h : t < ticksPerDay) (p d m y : Bool)
    (lo hi : Nat) :
    pickedTicks day t / ticksPerDay = day ∧ pickedTicks day t % ticksPerDay = t ∧
    (dateUsesPlatform p d m y = true ↔ (p = true ∧ d = true ∧ m = true ∧ y = true)) ∧
    dateRange lo hi = ((lo, 1, 1), (hi, 12, 31)) := by
  unfold pickedTicks ticksPerDay at *
  refine ⟨by omega, by omega, ?_, rfl⟩
  cases p <;> cases d <;> cases m <;> cases y <;> simp [dateUsesPlatform]

/-- The state of a `CalendarDatePicker` while the picker of the platform is shown. -/
structure Calendar where
  selected : Option Nat
  closedRaised : Nat
  deriving DecidableEq, Repr

/-- The `completed` of `try_show_platform_picker`: a picked date is selected, then
    `CalendarClosed` is raised (also for a dismissal). -/
def calendarCompleted (c : Calendar) (picked : Option Nat) : Calendar :=
  ⟨if picked.isSome then picked else c.selected, c.closedRaised + 1⟩

/-- Whether the picker of the platform may stand for the calendar. -/
def calendarUsesPlatform (hasPicker : Bool) (blackoutDates : Nat) : Bool :=
  hasPicker && blackoutDates == 0

/-- `calendar_date_picker/calendar_date_picker.rs` (L1247-L1275): a calendar with blackout dates
    keeps its drawn calendar; the completion raises `CalendarClosed` once and changes the selected
    date only when the user picked one. -/
theorem calendar_picker_closed_once (c : Calendar) (d b : Nat) (hb : 0 < b) :
    calendarUsesPlatform true b = false ∧ calendarUsesPlatform true 0 = true ∧
    calendarCompleted c (some d) = ⟨some d, c.closedRaised + 1⟩ ∧
    calendarCompleted c none = ⟨c.selected, c.closedRaised + 1⟩ := by
  refine ⟨?_, rfl, rfl, rfl⟩
  simp [calendarUsesPlatform]; omega

end FerroLean.Src.FerroUI.Controls.PlatformPickerP17
