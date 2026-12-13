/-!
  # src/Windows/FerroUI.Win32 :: `win32_platform_settings.rs` (#1832)

  The text size and scroll bar settings of Windows: the factor of `UISettings.TextScaleFactor`
  (`text_scale_factor_from`), the meaning of a `WM_SETTINGCHANGE` (`setting_change_of`: high
  contrast, the animation effects, or the name of the setting), the read of
  `UISettings.AutoHideScrollBars` (`read_auto_hide_scroll_bars`), and the cached values with their
  change events (`text_scale_factor`, `on_ui_settings_changed`).

  The factor is an integer in hundredths (1 is 100); a value that is not finite is `none`.
-/

namespace FerroLean.Src.Windows.FerroUI.Win32.OsSettingsP17

/-- `text_scale_factor_from`: a finite factor of at least 1 is kept, any other is 1. -/
def textScaleFactorFrom (v : Option Int) : Int :=
  match v with
  | some x => if 100 ≤ x then x else 100
  | none => 100

/-- `win32_platform_settings.rs` (L167-L173): the factor is never below 1; 1 to 2.25 and a value
    above the documented range are kept, a value below 1 or not finite is the normal size, and
    reading a read factor again changes nothing. -/
theorem text_scale_factor_at_least_one (v : Option Int) :
    100 ≤ textScaleFactorFrom v ∧
    textScaleFactorFrom (some (textScaleFactorFrom v)) = textScaleFactorFrom v ∧
    textScaleFactorFrom (some 225) = 225 ∧ textScaleFactorFrom (some 300) = 300 ∧
    textScaleFactorFrom (some 50) = 100 ∧ textScaleFactorFrom none = 100 := by
  refine ⟨?_, ?_, rfl, rfl, rfl, rfl⟩
  · cases v with
    | none => decide
    | some x => unfold textScaleFactorFrom; split <;> omega
  · cases v with
    | none => rfl
    | some x =>
      by_cases hx : 100 ≤ x
      · simp [textScaleFactorFrom, hx]
      · simp [textScaleFactorFrom, hx]

inductive SettingChange | colorValues | language | accessibility deriving DecidableEq, Repr

def spiSetHighContrast : Nat := 0x0043
def spiSetClientAreaAnimation : Nat := 0x1043

/-- `setting_change`: the name of the changed setting. -/
def settingChange (name : Option String) : Option SettingChange :=
  match name with
  | some "ImmersiveColorSet" => some .colorValues
  | some "WindowsThemeElement" => some .colorValues
  | some "intl" => some .language
  | _ => none

/-- `setting_change_of`: the action first, then the name. -/
def settingChangeOf (action : Nat) (name : Option String) : Option SettingChange :=
  if action = spiSetHighContrast then some .colorValues
  else if action = spiSetClientAreaAnimation then some .accessibility
  else settingChange name

/-- `win32_platform_settings.rs` (L112-L153): high contrast is a change of the colour values
    whatever the name, the animation effects an accessibility change, and otherwise the name says
    (the colour set and theme element are colours, `intl` the language, any other nothing). -/
theorem setting_change_by_action_first (name : Option String) :
    settingChangeOf 0x0043 name = some .colorValues ∧
    settingChangeOf 0x1043 name = some .accessibility ∧
    settingChangeOf 0 (some "ImmersiveColorSet") = some .colorValues ∧
    settingChangeOf 0 (some "intl") = some .language ∧
    settingChangeOf 0 (some "Policy") = none ∧ settingChangeOf 0 none = none := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- `read_auto_hide_scroll_bars`: before `IUISettings5`, or a failed read, scroll bars hide;
    `AutoHideScrollBars` false (0) shows them. -/
def readAutoHide (supported : Bool) (read : Option Nat) : Bool :=
  if !supported then true
  else match read with
    | some 0 => false
    | _ => true

/-- `text_scale_factor` and `auto_hide_scroll_bars`: the kept value, else the value read, kept
    only while the platform follows the change events of `UISettings`. -/
def cachedRead {α : Type} (kept : Option α) (read : α) (follows : Bool) : α × Option α :=
  match kept with
  | some v => (v, kept)
  | none => (read, if follows then some read else none)

/-- `on_ui_settings_changed`: the kept value is dropped and read again; the change is announced
    when the value differs from the kept one. -/
def onChanged {α : Type} [DecidableEq α] (kept : Option α) (read : α) (follows : Bool) :
    Option α × Bool :=
  let now := cachedRead none read follows
  (now.2, kept != some now.1)

/-- `win32_platform_settings.rs` (L426-L481): an older system and a failed read keep scroll bars
    hiding and only "Always show scrollbars" shows them; a kept value answers without a read; a
    platform without the events keeps nothing, so each question reads the system; an event that
    leaves the value as it was announces nothing, one that changes it announces it once and keeps
    the new value. -/
theorem ui_settings_cached_and_announced (k r : Int) (follows : Bool) (h : k ≠ r) :
    readAutoHide false (some 0) = true ∧ readAutoHide true none = true ∧
    readAutoHide true (some 0) = false ∧ readAutoHide true (some 1) = true ∧
    cachedRead (some k) r follows = (k, some k) ∧
    (cachedRead none r false).2 = none ∧
    onChanged (some r) r true = (some r, false) ∧
    onChanged (some k) r true = (some r, true) := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · simp [onChanged, cachedRead]
  · simp [onChanged, cachedRead, h]

end FerroLean.Src.Windows.FerroUI.Win32.OsSettingsP17
