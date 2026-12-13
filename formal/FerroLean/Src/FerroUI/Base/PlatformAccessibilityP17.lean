/-!
  # src/FerroUI.Base :: `platform/i_platform_settings.rs`, `platform/platform_color_values.rs` (#1829, #1832)

  The accessibility settings of the core: the three contrasts (`PlatformContrast`, with the values
  of its `repr(i32)`), the values of a platform that reports none
  (`PlatformAccessibilityValues::DEFAULT`), the contrast of a reported one and the colour values
  (`contrast_of`: forced colours only where the platform reports none while its colour values ask
  for high contrast), and WinUI's text scale curve (`scaled_font_size`).

  The curve is modelled on integers in hundredths (a size of 14 px is 1400, a factor of 2.25 is
  225); its bonus `max(18 - e ln s, 0)` is a parameter, and the concrete vectors use the values of
  `18 - e ln s` rounded to hundredths at the sizes they name.
-/

namespace FerroLean.Src.FerroUI.Base.PlatformAccessibilityP17

/-- `PlatformContrast`, in the order of its declaration. -/
inductive Contrast
  | normal | more | forcedColors
  deriving DecidableEq, Repr

/-- The `repr(i32)` value of a contrast. -/
def Contrast.code : Contrast → Nat
  | .normal => 0 | .more => 1 | .forcedColors => 2

/-- `PlatformAccessibilityValues`, the factor in hundredths. -/
structure Values where
  textScaleFactor : Int
  boldTextEnabled : Bool
  contrast : Contrast
  autoHideScrollBars : Bool
  deriving DecidableEq, Repr

/-- `PlatformAccessibilityValues::DEFAULT`. -/
def defaultValues : Values := ⟨100, false, .normal, true⟩

/-- `platform_color_values.rs` (L31-L42) and `i_platform_settings.rs` (L219-L224): the three
    contrasts have the values 0, 1 and 2, and a platform that reports nothing has a factor of 1,
    no bold text, no contrast of its own and scroll bars that hide. -/
theorem accessibility_defaults :
    [Contrast.normal, .more, .forcedColors].map Contrast.code = [0, 1, 2] ∧
    defaultValues.textScaleFactor = 100 ∧ defaultValues.boldTextEnabled = false ∧
    defaultValues.contrast = .normal ∧ defaultValues.autoHideScrollBars = true := by
  decide

/-- `contrast_of`: the reported contrast, and forced colours where none is reported while the
    colour values ask for high contrast (`high`). -/
def contrastOf (reported : Contrast) (high : Bool) : Contrast :=
  match reported with
  | .normal => if high then .forcedColors else .normal
  | c => c

/-- `contrast` of `dyn IPlatformSettings`: the contrast of the registered accessibility settings,
    `Normal` where none are registered, through `contrast_of`. -/
def contractContrast (registered : Option Contrast) (high : Bool) : Contrast :=
  contrastOf (registered.getD .normal) high

/-- `i_platform_settings.rs` (L167-L183): a reported contrast always wins; only a platform that
    reports none answers forced colours, and exactly when its colour values ask for high contrast;
    the derivation is idempotent, and without registered settings the contrast follows the colour
    values alone, as before. -/
theorem contrast_reported_first (r : Contrast) (high : Bool) (h : r ≠ .normal) :
    contrastOf r high = r ∧
    contrastOf .normal true = .forcedColors ∧ contrastOf .normal false = .normal ∧
    contrastOf (contrastOf r high) high = contrastOf r high ∧
    contractContrast none high = (if high then .forcedColors else .normal) := by
  refine ⟨?_, rfl, rfl, ?_, ?_⟩
  · cases r <;> simp_all [contrastOf]
  · cases r <;> cases high <;> rfl
  · cases high <;> rfl

/-- `scaled_font_size` in hundredths: a factor of 1 (100) or a size of 0 or less gives the size
    back; otherwise the size, at least 1 (100), grows by the clamped bonus times the factor above 1. -/
def scaledFontSize (bonus : Int → Int) (size factor : Int) : Int :=
  if factor = 100 ∨ size ≤ 0 then size
  else
    let input := max size 100
    input + max (bonus input) 0 * (factor - 100) / 100

/-- The identity cases of `scaled_font_size`, and below 1 px a size scales as 1 px. -/
theorem scaled_font_size_identity_cases (bonus : Int → Int) (size factor : Int) :
    scaledFontSize bonus size 100 = size ∧
    (size ≤ 0 → scaledFontSize bonus size factor = size) ∧
    (factor ≠ 100 → 0 < size → size ≤ 100 →
      scaledFontSize bonus size factor = scaledFontSize bonus 100 factor) := by
  refine ⟨by simp [scaledFontSize], fun h => by simp [scaledFontSize, h], fun hf h0 h1 => ?_⟩
  have hs : ¬ size ≤ 0 := by omega
  have hm : max size 100 = 100 := by omega
  have hm' : max (100 : Int) 100 = 100 := by decide
  simp [scaledFontSize, hs, hm, hm', hf]

/-- `i_platform_settings.rs` (L241-L248): at a factor of at least 1, text never shrinks, whatever
    the curve: the bonus is clamped at 0 and the size is taken as at least 1. -/
theorem scaled_font_size_never_shrinks (bonus : Int → Int) (size factor : Int)
    (hf : 100 ≤ factor) : size ≤ scaledFontSize bonus size factor := by
  unfold scaledFontSize
  split
  · exact Int.le_refl _
  · have h1 : size ≤ max size 100 := Int.le_max_left _ _
    have h2 : 0 ≤ max (bonus (max size 100)) 0 * (factor - 100) / 100 :=
      Int.ediv_nonneg (Int.mul_nonneg (Int.le_max_right _ _) (by omega)) (by decide)
    simp only
    omega

/-- `18 - e ln s` in hundredths at the sizes of the vectors (in hundredths of a pixel); text of
    800 px and more has none. -/
def winuiBonus (input : Int) : Int :=
  if input = 100 then 1800 else if input = 1200 then 1125 else if input = 1400 then 1083
  else if input = 2400 then 936 else if input = 4800 then 748 else if input = 6800 then 653
  else 0

/-- The vectors of the tests: body text (14) at the largest Windows factor (2.25) grows by more
    than half and less than the factor; at a factor of 2 small text grows more than large text
    (12, 24, 48: cross-multiplied ratios); text of 800 px keeps its size; 0.5 px scales as 1 px. -/
theorem winui_curve_vectors :
    scaledFontSize winuiBonus 1400 225 = 2753 ∧
    1400 * 3 / 2 < scaledFontSize winuiBonus 1400 225 ∧
    scaledFontSize winuiBonus 1400 225 < 1400 * 225 / 100 ∧
    scaledFontSize winuiBonus 1200 200 * 2400 > scaledFontSize winuiBonus 2400 200 * 1200 ∧
    scaledFontSize winuiBonus 2400 200 * 4800 > scaledFontSize winuiBonus 4800 200 * 2400 ∧
    scaledFontSize winuiBonus 80000 200 = 80000 ∧
    scaledFontSize winuiBonus 50 200 = scaledFontSize winuiBonus 100 200 := by
  decide

end FerroLean.Src.FerroUI.Base.PlatformAccessibilityP17
