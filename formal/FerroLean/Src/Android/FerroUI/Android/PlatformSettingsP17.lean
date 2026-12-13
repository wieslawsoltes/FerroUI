/-!
  # src/Android/FerroUI.Android :: `platform/android_platform_settings.rs` (#1829, #1832)

  The text size, bold text, contrast and motion settings of Android: the four values
  `PlatformHelper.getTextSettingsValues` answers (`text_settings_from_values`), what a
  configuration change announces and when the cache of the curve is emptied
  (`update_text_settings`), the accessibility values (`get_accessibility_values`: bold text for a
  positive font weight adjustment, more contrast for high contrast text), and the text size
  (`text_scale`: linear before API 34, the curve of the system from API 34, asked once per size
  in a cache of at most 256 sizes).

  The font scale and the sizes are integers in hundredths (a scale of 1 is 100); the flags the
  helper answers as floats are integers, 0 for false.
-/

namespace FerroLean.Src.Android.FerroUI.Android.PlatformSettingsP17

/-- `TextSettings`. -/
structure TextSettings where
  fontScale : Int
  fontWeightAdjustment : Int
  nonlinearFontScale : Bool
  animatorsEnabled : Bool
  deriving DecidableEq, Repr

/-- `TextSettings::default`: the normal size, no adjustment, linear, animations on. -/
def TextSettings.default : TextSettings := ⟨100, 0, false, true⟩

/-- `same_text`: the settings that change text, not the animations. -/
def TextSettings.sameText (a b : TextSettings) : Bool :=
  a.fontScale == b.fontScale && a.fontWeightAdjustment == b.fontWeightAdjustment &&
    a.nonlinearFontScale == b.nonlinearFontScale

/-- `text_settings_from_values`: fewer than four values are the default; a scale of 0 or less is 1. -/
def fromValues (values : List Int) : TextSettings :=
  match values with
  | v0 :: v1 :: v2 :: v3 :: _ => ⟨if 0 < v0 then v0 else 100, v1, v2 != 0, v3 != 0⟩
  | _ => TextSettings.default

/-- `android_platform_settings.rs` (L82-L86, L586-L596): an old helper or a failed call (fewer
    than four values) reads the default settings; the font scale read is always positive; the
    flags are the values that are not 0. -/
theorem from_values_defaults (values : List Int) :
    0 < (fromValues values).fontScale ∧
    (values.length < 4 → fromValues values = TextSettings.default) ∧
    fromValues [130, 300, 1, 0] = ⟨130, 300, true, false⟩ ∧
    fromValues [-5, 0, 0, 1] = TextSettings.default := by
  refine ⟨?_, ?_, by decide, by decide⟩
  · unfold fromValues; split
    · simp only; split <;> omega
    · decide
  · intro h; unfold fromValues; split
    · simp at h; omega
    · rfl

/-- `update_text_settings`: whether the cache of the curve is emptied, and whether the change is
    announced (with the contrast, by `on_receive`). -/
def updateText (old new : TextSettings) : Bool × Bool :=
  (!old.sameText new, !old.sameText new || old.animatorsEnabled != new.animatorsEnabled)

/-- `get_accessibility_values`: the factor, bold text, and more contrast for high contrast text. -/
def boldText (s : TextSettings) : Bool := decide (0 < s.fontWeightAdjustment)

inductive Contrast | normal | more deriving DecidableEq, Repr

def contrastOf (highContrastText : Bool) : Contrast := if highContrastText then .more else .normal

/-- `android_platform_settings.rs` (L198-L209, L304-L310, L400-L413): the same settings again
    announce nothing; a new font scale or font weight adjustment empties the cache and is
    announced; removing animations is announced and keeps the cache; bold text is a positive
    adjustment only (a negative one makes text lighter); high contrast text is more contrast. -/
theorem text_change_announced (s : TextSettings) :
    updateText s s = (false, false) ∧
    updateText TextSettings.default ⟨115, 0, false, true⟩ = (true, true) ∧
    updateText ⟨115, 0, false, true⟩ ⟨115, 300, false, true⟩ = (true, true) ∧
    updateText TextSettings.default ⟨100, 0, false, false⟩ = (false, true) ∧
    boldText ⟨115, 300, false, true⟩ = true ∧ boldText ⟨115, -100, false, true⟩ = false ∧
    contrastOf true = .more ∧ contrastOf false = .normal := by
  refine ⟨?_, by decide, by decide, by decide, by decide, by decide, rfl, rfl⟩
  simp [updateText, TextSettings.sameText]

def cacheLimit : Nat := 256

/-- `text_scale`: the size for `size` at the settings, with the cache of the curve (sizes and the
    sizes the system gave) and the curve of the system (`none` for a size it cannot scale). -/
def textScale (s : TextSettings) (cache : List (Int × Int)) (system : Int → Option Int) (size : Int) :
    Int × List (Int × Int) :=
  if s.nonlinearFontScale && s.fontScale != 100 && decide (0 < size) then
    match cache.lookup size with
    | some v => (v, cache)
    | none =>
      let scaled := match system size with
        | some x => if 0 < x then x else size * s.fontScale / 100
        | none => size * s.fontScale / 100
      ((scaled), (if cacheLimit ≤ cache.length then [] else cache) ++ [(size, scaled)])
  else (size * s.fontScale / 100, cache)

/-- `android_platform_settings.rs` (L415-L435): the cache never grows past 256 sizes; a size in
    it is answered from it without asking the system; the linear curve (before API 34, or a scale
    of 1, or a size of 0 or less) asks nothing and keeps the cache. -/
theorem text_scale_cache_bounded (s : TextSettings) (cache : List (Int × Int))
    (system : Int → Option Int) (size v : Int) (h : cache.length ≤ cacheLimit) :
    (textScale s cache system size).2.length ≤ cacheLimit ∧
    (s.nonlinearFontScale = false → textScale s cache system size = (size * s.fontScale / 100, cache)) ∧
    (s.nonlinearFontScale = true → s.fontScale ≠ 100 → 0 < size → cache.lookup size = some v →
      textScale s cache system size = (v, cache)) := by
  refine ⟨?_, fun hn => by simp [textScale, hn], fun hn hf hs hl => by simp [textScale, hn, hf, hs, hl]⟩
  unfold textScale
  split
  · split
    · exact h
    · simp only
      split
      · simp [cacheLimit]
      · simp only [List.length_append, List.length_singleton]
        simp [cacheLimit] at *
        omega
  · exact h

/-- The vectors of the tests, at a font scale of 2 on the curve of the test (12 and less linear,
    above it half the growth): 10 becomes 20, 32 becomes 54; a cached size is answered again. -/
def testCurve (size : Int) : Option Int :=
  if size ≤ 1200 then some (size * 2) else some (2400 + (size - 1200) * 3 / 2)

theorem text_scale_vectors :
    (textScale ⟨200, 0, true, true⟩ [] testCurve 1000).1 = 2000 ∧
    (textScale ⟨200, 0, true, true⟩ [] testCurve 3200).1 = 5400 ∧
    (textScale ⟨200, 0, true, true⟩ [(1000, 2000)] testCurve 1000) = (2000, [(1000, 2000)]) ∧
    (textScale ⟨130, 0, false, true⟩ [] testCurve 1000).1 = 1300 ∧
    (textScale ⟨200, 0, true, true⟩ [] testCurve 0).1 = 0 := by
  decide

end FerroLean.Src.Android.FerroUI.Android.PlatformSettingsP17
