/-!
  # native/FerroUI.Native :: `src/OSX/FrnPickerPanels.h`, `src/OSX/FrnPickerPanels.mm` (#1855)

  The shared color and font panels as the pickers of the framework: one object serves every top
  level, the picker that opened a panel last is told its value, and a picker that loses the panels
  to another is told once at the handover (`finish` before a new panel); `close` releases the panel
  without telling anyone. A color goes to the framework as ARGB with clamped channels
  (`ToArgb`), which `TopLevelImpl::ShowColorPanel` unpacks to the same channels; a change of the
  other panel does not count as a change.
-/

namespace FerroLean.Native.FerroUINative.OSXPickers

/-- The shared object: the picker (its events) told next, and the pickers told so far. -/
structure Shared where
  owner : Option Nat
  told : List Nat
  deriving DecidableEq, Repr

/-- `showColor:` / `showFontFamily:` by picker `o`: `finish` tells the current picker, then `o`
    takes the panels. -/
def open_ (o : Nat) (s : Shared) : Shared := ⟨some o, s.told ++ s.owner.toList⟩

/-- `panelWillClose:`: the user closed the panel; `finish` tells the picker. -/
def userClosed (s : Shared) : Shared := ⟨none, s.told ++ s.owner.toList⟩

/-- `close`: the panel is released; its picker is not told. -/
def close (s : Shared) : Shared := ⟨none, s.told⟩

theorem shows_tell_in_order (os : List Nat) (o : Option Nat) (r : List Nat) :
    (os.foldl (fun s x => open_ x s) ⟨o, r⟩).told ++
      (os.foldl (fun s x => open_ x s) ⟨o, r⟩).owner.toList = r ++ o.toList ++ os := by
  induction os generalizing o r with
  | nil => simp
  | cons x xs ih =>
    simp only [List.foldl_cons]
    rw [show open_ x ⟨o, r⟩ = ⟨some x, r ++ o.toList⟩ from rfl, ih]
    simp

/-- `FrnPickerPanels.h` (L5-L14): when pickers open the shared panels one after another and the
    user then closes the panel, every picker is told exactly once, in the order they opened it,
    the last one by the close; `close` tells nobody. -/
theorem shared_panels_tell_each_picker_once (os : List Nat) (o : Nat) :
    (userClosed (os.foldl (fun s x => open_ x s) ⟨none, []⟩)).told = os ∧
    (close ((os ++ [o]).foldl (fun s x => open_ x s) ⟨none, []⟩)).told = os ∧
    (userClosed (close (open_ o ⟨none, []⟩))).told = [] := by
  refine ⟨?_, ?_, rfl⟩
  · have := shows_tell_in_order os none []
    simpa [userClosed] using this
  · rw [List.foldl_append]
    simp only [List.foldl_cons, List.foldl_nil]
    change (os.foldl (fun s x => open_ x s) ⟨none, []⟩).told ++
      (os.foldl (fun s x => open_ x s) ⟨none, []⟩).owner.toList = os
    simpa using shows_tell_in_order os none []

/-- A channel of `ToArgb`: `lround(clamp(v, 0, 1) * 255)`, on the rounded value. -/
def channel (x : Int) : Int := max 0 (min x 255)

/-- `ToArgb`: alpha, red, green and blue in the bytes 3 to 0. -/
def toArgb (a r g b : Int) : Int :=
  channel a * 2 ^ 24 + channel r * 2 ^ 16 + channel g * 2 ^ 8 + channel b

/-- `TopLevelImpl::ShowColorPanel`: the channels of an ARGB value. -/
def unpack (argb : Int) : Int × Int × Int × Int :=
  ((argb / 2 ^ 24) % 256, (argb / 2 ^ 16) % 256, (argb / 2 ^ 8) % 256, argb % 256)

/-- `FrnPickerPanels.mm` (L8-L19): every channel is clamped to 0..255, the value fits 32 bits,
    and unpacking it as `ShowColorPanel` does gives the same four channels back. -/
theorem to_argb_channels_roundtrip (a r g b : Int) :
    0 ≤ toArgb a r g b ∧ toArgb a r g b < 2 ^ 32 ∧
    unpack (toArgb a r g b) = (channel a, channel r, channel g, channel b) ∧
    channel 300 = 255 ∧ channel (-4) = 0 ∧ toArgb 255 255 0 0 = 0xFFFF0000 := by
  unfold unpack toArgb channel
  refine ⟨by omega, by omega, ?_, by decide, by decide, by decide⟩
  simp only [Prod.mk.injEq]
  refine ⟨by omega, by omega, by omega, by omega⟩

inductive Panel | none | color | font
  deriving DecidableEq, Repr

/-- The state of the panels: which panel is the picker, whether there are events, whether the
    value changed, and what the events were told (the kind and the change flag). -/
structure Panels where
  panel : Panel
  events : Bool
  changed : Bool
  told : List (Panel × Bool)
  deriving DecidableEq, Repr

inductive Action | colorChanged | changeFont
  deriving DecidableEq, Repr

/-- `colorChanged:` and `changeFont:` count only for their own panel. -/
def act (s : Panels) : Action → Panels
  | .colorChanged => if s.panel = .color then { s with changed := true } else s
  | .changeFont => if s.panel = .font then { s with changed := true } else s

/-- `finish`: the events are told once, and the panel is released (`releasePanel`). -/
def finish (s : Panels) : Panels :=
  ⟨.none, false, false, if s.events then s.told ++ [(s.panel, s.changed)] else s.told⟩

/-- `close`: released without telling. -/
def closePanel (s : Panels) : Panels := ⟨.none, false, false, s.told⟩

def showColor (s : Panels) : Panels := { finish s with panel := .color, events := true }

theorem font_change_ignored (as : List Action) (hs : ∀ x ∈ as, x = .changeFont) (c : Bool)
    (t : List (Panel × Bool)) : as.foldl act ⟨.color, true, c, t⟩ = ⟨.color, true, c, t⟩ := by
  induction as with
  | nil => rfl
  | cons x xs ih =>
    rw [hs x List.mem_cons_self]
    simp only [List.foldl_cons, act]
    exact ih (fun y hy => hs y (List.mem_cons_of_mem _ hy))

/-- `FrnPickerPanels.mm` (L45-L170): a color panel closed by the user tells its picker once, with
    a change only after `colorChanged:`; a font change does not change a color; a second close and
    a `close` tell nothing more. -/
theorem color_panel_tells_once (as : List Action) (hs : ∀ x ∈ as, x = .changeFont) :
    (finish (act (showColor ⟨.none, false, false, []⟩) .colorChanged)).told = [(.color, true)] ∧
    (finish (as.foldl act (showColor ⟨.none, false, false, []⟩))).told = [(.color, false)] ∧
    (finish (finish (showColor ⟨.none, false, false, []⟩))).told = [(.color, false)] ∧
    (finish (closePanel (showColor ⟨.none, false, false, []⟩))).told = [] := by
  refine ⟨rfl, ?_, rfl, rfl⟩
  rw [show showColor ⟨.none, false, false, []⟩ = ⟨.color, true, false, []⟩ from rfl,
    font_change_ignored as hs]
  rfl

end FerroLean.Native.FerroUINative.OSXPickers
