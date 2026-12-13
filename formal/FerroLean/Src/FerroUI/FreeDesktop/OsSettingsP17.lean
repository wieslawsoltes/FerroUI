/-!
  # src/FerroUI.FreeDesktop :: `dbus_platform_settings.rs` (#1832)

  The motion preference and the contrast of the settings portal (`org.freedesktop.appearance`):
  the value of `reduced-motion` (`to_reduced_motion`, through the variants around it), what the
  first read announces (`first_accessibility_read_changes`), the announcement of a change
  (`SettingChanged` of `contrast` and `reduced-motion`), and `animations_enabled`.
-/

namespace FerroLean.Src.FerroUI.FreeDesktop.OsSettingsP17

/-- The D-Bus values the portal answers: a number, a string, or a variant around a value. -/
inductive Variant
  | u32 (n : Nat)
  | str (s : String)
  | variant (inner : Variant)
  deriving DecidableEq, Repr

/-- `unwrap_variant`: the value inside the variants. -/
def unwrapVariant : Variant → Variant
  | .variant inner => unwrapVariant inner
  | v => v

/-- `to_reduced_motion`: 1 asks for reduced motion, another number does not, a value that is not
    a number is no answer. -/
def toReducedMotion (v : Variant) : Option Bool :=
  match unwrapVariant v with
  | .u32 n => some (n == 1)
  | _ => none

/-- `to_contrast`: 1 is high contrast (`true`), another number none. -/
def toContrast (v : Variant) : Option Bool :=
  match unwrapVariant v with
  | .u32 n => some (n == 1)
  | _ => none

/-- `dbus_platform_settings.rs` (L44-L49, L69-L92): the values of the portal, also inside any
    number of variants: 1 is reduced motion, 0 and every other number is no preference, and a
    string is passed over; `contrast` is read the same way. -/
theorem to_reduced_motion_values (n k : Nat) (s : String) :
    toReducedMotion (.u32 1) = some true ∧ toReducedMotion (.u32 0) = some false ∧
    toReducedMotion (.u32 2) = some false ∧ toReducedMotion (.str s) = none ∧
    toContrast (.variant (.u32 1)) = some true ∧
    toReducedMotion (Nat.repeat Variant.variant k (.u32 n)) = some (n == 1) := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, ?_⟩
  induction k with
  | zero => rfl
  | succ k ih => simpa [Nat.repeat, toReducedMotion, unwrapVariant] using ih

/-- `first_accessibility_read_changes`: the first answers of the portal are announced only where
    they differ from the defaults (normal contrast, animations on). -/
def firstReadChanges (highContrast : Option Bool) (reducedMotion : Option Bool) : Bool :=
  highContrast == some true || reducedMotion == some true

/-- The kept answers of the portal. -/
structure Kept where
  contrast : Option Bool
  reducedMotion : Option Bool
  deriving DecidableEq, Repr

/-- `SettingChanged` of `reduced-motion`: a number replaces the kept answer (none is no
    preference) and is announced when it differs; any other value is passed over. -/
def reducedMotionChanged (k : Kept) (v : Variant) : Kept × Bool :=
  match toReducedMotion v with
  | some r => ({ k with reducedMotion := some r }, k.reducedMotion.getD false != r)
  | none => (k, false)

/-- `animations_enabled`: animations play until the portal says reduced motion. -/
def animationsEnabled (k : Kept) : Bool := !k.reducedMotion.getD false

/-- `dbus_platform_settings.rs` (L97-L102, L230-L240, L314-L323, L365-L368): the first read
    announces only high contrast or reduced motion; before the portal answers animations play;
    reduced motion stops them and is announced once, the same value again is not, and a value that
    is not a number changes nothing. -/
theorem reduced_motion_announced_once (k : Kept) (s : String) :
    firstReadChanges none none = false ∧ firstReadChanges (some false) (some false) = false ∧
    firstReadChanges (some true) none = true ∧ firstReadChanges none (some true) = true ∧
    animationsEnabled ⟨none, none⟩ = true ∧
    reducedMotionChanged ⟨none, none⟩ (.u32 1) = (⟨none, some true⟩, true) ∧
    animationsEnabled (reducedMotionChanged ⟨none, none⟩ (.u32 1)).1 = false ∧
    reducedMotionChanged ⟨none, some true⟩ (.u32 1) = (⟨none, some true⟩, false) ∧
    reducedMotionChanged ⟨none, none⟩ (.u32 0) = (⟨none, some false⟩, false) ∧
    reducedMotionChanged k (.str s) = (k, false) := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end FerroLean.Src.FerroUI.FreeDesktop.OsSettingsP17
