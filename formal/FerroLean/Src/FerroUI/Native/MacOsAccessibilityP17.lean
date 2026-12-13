/-!
  # src/FerroUI.Native :: `mac_os_accessibility_settings.rs` (#1832)

  The accessibility settings of macOS: the contrast of "increase contrast" and of a high contrast
  appearance (`contrast_of`), the values (`get_accessibility_values`: overlay scroll bars hide,
  the legacy style shows them; no text scale or bold text of the system for applications), and the
  subscription that follows both the settings of the platform and the scroller style
  (`accessibility_settings_changed`, disposed from both).
-/

namespace FerroLean.Src.FerroUI.Native.MacOsAccessibilityP17

inductive Contrast | normal | more | forcedColors deriving DecidableEq, Repr

/-- `contrast_of`: increase contrast is more contrast, also where the appearance then reports a
    high contrast preference; a high contrast appearance alone is forced colours. -/
def contrastOf (increaseContrast highPreference : Bool) : Contrast :=
  if increaseContrast then .more else if highPreference then .forcedColors else .normal

/-- `NSScrollerStyleOverlay`. -/
def overlayStyle : Int := 1

/-- `get_accessibility_values`: the factor (in hundredths), bold text, the contrast, and whether
    scroll bars hide, for the scroller style and the two contrast settings. -/
def values (increaseContrast highPreference : Bool) (scrollerStyle : Option Int) :
    Int × Bool × Contrast × Bool :=
  (100, false, contrastOf increaseContrast highPreference,
    match scrollerStyle with
    | some style => style == overlayStyle
    | none => true)

/-- `mac_os_accessibility_settings.rs` (L31, L98-L157): increase contrast is more contrast with
    and without the high contrast preference it brings, a high contrast appearance alone is forced
    colours; overlay scrollers hide, the legacy style (0) always shows scroll bars, a system
    without `NSScroller` hides them; the text scale stays 1 without bold text. -/
theorem mac_contrast_and_scroll_bars (hp : Bool) (style : Int) :
    contrastOf true hp = .more ∧ contrastOf false true = .forcedColors ∧
    contrastOf false false = .normal ∧
    (values false false (some style)).2.2.2 = decide (style = 1) ∧
    (values false false (some 0)).2.2.2 = false ∧ (values false false none).2.2.2 = true ∧
    (values true hp none).1 = 100 ∧ (values true hp none).2.1 = false := by
  refine ⟨rfl, rfl, rfl, ?_, rfl, rfl, rfl, rfl⟩
  simp [values, overlayStyle]
  constructor <;> intro h <;> omega

/-- The handlers of the platform settings and of the scroller style, as tokens. -/
structure Handlers where
  platform : List Nat
  scroller : List Nat
  deriving DecidableEq, Repr

/-- `accessibility_settings_changed`: the handler is added to both lists. -/
def subscribe (h : Handlers) (t : Nat) : Handlers := ⟨h.platform ++ [t], h.scroller ++ [t]⟩

/-- The disposable of the subscription: the handler is removed from both. -/
def dispose (h : Handlers) (t : Nat) : Handlers :=
  ⟨h.platform.filter (· != t), h.scroller.filter (· != t)⟩

/-- `mac_os_accessibility_settings.rs` (L195-L203): one subscription hears both the changes of the
    platform settings and of the scroller style; disposing it removes exactly it from both, so a
    disposed handler hears neither again. -/
theorem mac_subscription_both_sources (h : Handlers) (t : Nat)
    (hp : t ∉ h.platform) (hs : t ∉ h.scroller) :
    t ∈ (subscribe h t).platform ∧ t ∈ (subscribe h t).scroller ∧
    dispose (subscribe h t) t = h := by
  refine ⟨by simp [subscribe], by simp [subscribe], ?_⟩
  have keep : ∀ l : List Nat, t ∉ l → (l ++ [t]).filter (· != t) = l := by
    intro l hl
    rw [List.filter_append]
    have h1 : l.filter (· != t) = l := by
      apply List.filter_eq_self.mpr
      intro a ha
      have : a ≠ t := fun e => hl (e ▸ ha)
      simpa using this
    simp [h1]
  cases h with
  | mk p s => simp only [dispose, subscribe, keep p hp, keep s hs]

end FerroLean.Src.FerroUI.Native.MacOsAccessibilityP17
