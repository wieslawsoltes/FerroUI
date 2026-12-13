/-!
  # src/Browser/FerroUI.Browser :: `browser_platform_settings.rs`, `webapp/modules/ferroui/dom.ts` (#1829, #1833)

  The contrast and motion settings of the page: the contrast of the two media queries
  (`contrast_of`: `forced-colors: active` before `prefers-contrast: more`), the announcement of a
  change of the contrast or of reduced motion (`on_media_changed`,
  `on_animations_enabled_changed`), and the three values the page reports at start-up
  (`DomHelper.getDarkMode` in `dom.ts`, read by `ensure_settings`).
-/

namespace FerroLean.Src.Browser.FerroUI.Browser.OsSettingsP17

inductive Contrast | normal | more | forcedColors deriving DecidableEq, Repr

/-- `contrast_of`: forced colours first, then more contrast. -/
def contrastOf (forced more : Bool) : Contrast :=
  if forced then .forcedColors else if more then .more else .normal

/-- `browser_platform_settings.rs` (L110-L118): forced colours win over more contrast (the high
    contrast of a theme is forced colours), more contrast alone keeps the colours, and the page
    reports normal contrast only with neither query. -/
theorem browser_contrast_forced_first (more : Bool) :
    contrastOf true more = .forcedColors ∧ contrastOf false true = .more ∧
    contrastOf false false = .normal ∧
    (∀ f m, contrastOf f m = .normal ↔ f = false ∧ m = false) := by
  refine ⟨rfl, rfl, rfl, ?_⟩
  intro f m; cases f <;> cases m <;> decide

/-- The media state of the settings: forced colours, more contrast, and the reduced motion
    setting (`none` until the page reported it). -/
structure Media where
  forced : Bool
  more : Bool
  animations : Option Bool
  deriving DecidableEq, Repr

/-- `on_media_changed`: the new media, and whether an accessibility change is announced. -/
def onMediaChanged (m : Media) (forced more : Bool) : Media × Bool :=
  ({ m with forced := forced, more := more }, contrastOf m.forced m.more != contrastOf forced more)

/-- `on_animations_enabled_changed`. -/
def onAnimationsChanged (m : Media) (enabled : Bool) : Media × Bool :=
  ({ m with animations := some enabled }, m.animations != some enabled)

/-- `browser_platform_settings.rs` (L203-L232): a report that leaves the contrast as it was
    announces nothing (dark mode alone, or forced colours turned on while more contrast is also
    on and back), a change of the contrast is announced once, and a change of reduced motion is
    announced once and not again for the same value. -/
theorem browser_media_change_announced (m : Media) (e : Bool) :
    (onMediaChanged m m.forced m.more).2 = false ∧
    (onMediaChanged ⟨false, false, none⟩ false true).2 = true ∧
    (onMediaChanged ⟨false, true, none⟩ false true).2 = false ∧
    (onMediaChanged ⟨false, true, none⟩ true true).2 = true ∧
    (onAnimationsChanged (onAnimationsChanged m e).1 e).2 = false ∧
    (onAnimationsChanged ⟨false, false, some true⟩ false).2 = true := by
  refine ⟨by simp [onMediaChanged], by decide, by decide, by decide, ?_, by decide⟩
  simp [onAnimationsChanged]

/-- `getDarkMode` of `dom.ts`: dark mode, forced colours and more contrast as 1 or 0; three
    zeros where the page has no `matchMedia`. -/
def getDarkMode (hasMatchMedia dark forced more : Bool) : List Nat :=
  if hasMatchMedia then [if dark then 1 else 0, if forced then 1 else 0, if more then 1 else 0]
  else [0, 0, 0]

/-- `ensure_settings`: two or three values are read (dark mode, forced colours, more contrast
    where reported); any other length leaves the defaults (light, no contrast). -/
def readValues (values : List Nat) : Bool × Bool × Bool :=
  match values with
  | [d, f] => (decide (0 < d), decide (0 < f), false)
  | [d, f, m] => (decide (0 < d), decide (0 < f), decide (0 < m))
  | _ => (false, false, false)

/-- `dom.ts` (L279-L290) with `browser_platform_settings.rs` (L246-L250): the three media the
    page reports read back as they are; a page without `matchMedia` reads as light without
    contrast; the two values of an older page read without more contrast. -/
theorem dom_media_values_roundtrip (dark forced more : Bool) :
    readValues (getDarkMode true dark forced more) = (dark, forced, more) ∧
    readValues (getDarkMode false dark forced more) = (false, false, false) ∧
    readValues [1, 1] = (true, true, false) := by
  cases dark <;> cases forced <;> cases more <;> decide

end FerroLean.Src.Browser.FerroUI.Browser.OsSettingsP17
