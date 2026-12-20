/-!
  # src/FerroUI.CApi :: `headless.rs` (#2042)

  The headless area of the C ABI: argument checks that fail closed with `FERRO_INVALID_ARGUMENT`
  before the platform is touched, the gate of the headless mode, the refusal of every call where
  the platform does not exist (Android), and the frame numbers `ferro_headless_render` returns.
-/

namespace FerroLean.Src.FerroUICApi.HeadlessBridge

/-- `FerroStatus` codes of `src/FerroUI.CApi/lib.rs` used by the headless area. -/
def ferroOk : Int := 0
def ferroInvalidArgument : Int := -2
def ferroNotSupported : Int := -12
def ferroInvalidState : Int := -13

/-- `FERRO_HEADLESS_ACCENT`, the accent an argument of `0` stands for. -/
def headlessAccent : Int := 0xFF0078D7

/-- The argument checks of `ferro_headless_init`: a theme variant (`FERRO_THEME_LIGHT = 0`,
    `FERRO_THEME_DARK = 1`) and an accent in `0..=0xFFFFFFFF`, `0` meaning `FERRO_HEADLESS_ACCENT`.
    `none` is `FERRO_INVALID_ARGUMENT`; `some accent` the accent the platform is set up with. -/
def initArguments (theme accent : Int) : Option Int :=
  if theme ≠ 0 ∧ theme ≠ 1 then none
  else if accent < 0 ∨ 0xFFFFFFFF < accent then none
  else some (if accent = 0 then headlessAccent else accent)

/-- `src/FerroUI.CApi/headless.rs` (L63-L75): `ferro_headless_init` accepts exactly the two theme
    variants and a 32-bit colour; anything else fails closed before the UI thread is set up, and the
    accent it sets up is always a 32-bit colour (`0` becomes the default accent). -/
theorem capi_headless_init_arguments_fail_closed (theme accent : Int) :
    (initArguments theme accent = none ↔
      ((theme ≠ 0 ∧ theme ≠ 1) ∨ accent < 0 ∨ 0xFFFFFFFF < accent)) ∧
    (∀ a, initArguments theme accent = some a → 0 < a ∧ a ≤ 0xFFFFFFFF) ∧
    initArguments 0 0 = some headlessAccent := by
  refine ⟨?_, ?_, by decide⟩
  · unfold initArguments
    by_cases ht : theme ≠ 0 ∧ theme ≠ 1
    · simp [ht]
    · by_cases ha : accent < 0 ∨ 0xFFFFFFFF < accent
      · simp [ht, ha]
      · have h1 : (if theme ≠ 0 ∧ theme ≠ 1 then none
                   else if accent < 0 ∨ 4294967295 < accent then none
                   else some (if accent = 0 then headlessAccent else accent)) =
                   some (if accent = 0 then headlessAccent else accent) := by
          simp only [ht, ha, ↓reduceIte]
        rw [h1]
        constructor
        · intro h; cases h
        · intro h
          rcases h with h | h
          · exact absurd h ht
          · exact absurd h ha
  · intro a h
    unfold initArguments at h
    split at h
    · cases h
    · split at h
      · cases h
      · rename_i _ hr
        cases h
        split <;> simp_all [headlessAccent] <;> omega

/-- The gate every headless call goes through after its argument checks: where the platform does
    not exist (Android) the call is `FERRO_NOT_SUPPORTED`; otherwise it needs the headless mode
    (`check_headless`), and the clock calls also need the manual clock of `ferro_headless_init`. -/
def gate (android headlessMode : Bool) : Int :=
  if android then ferroNotSupported else if headlessMode then ferroOk else ferroInvalidState

/-- The status of `ferro_headless_advance(seconds)`: a non-finite or negative time is refused
    first, then the gate, then a clock that is not manual (`FERROUI_HEADLESS=1`). -/
def advanceStatus (finite negative android headlessMode manualClock : Bool) : Int :=
  if !finite || negative then ferroInvalidArgument
  else if gate android headlessMode ≠ ferroOk then gate android headlessMode
  else if manualClock then ferroOk else ferroInvalidState

/-- `src/FerroUI.CApi/headless.rs` (L121-L129, L601-L612, L1150-L1154, L1222-L1232): the refusal
    codes of the headless area are distinct failures; without the platform every call is
    `FERRO_NOT_SUPPORTED`, outside the headless mode `FERRO_INVALID_STATE`; the clock moves only
    for a finite, non-negative time in the headless mode with the manual clock. -/
theorem capi_headless_gate_and_advance_refusals (finite negative android headlessMode manualClock : Bool) :
    ferroInvalidArgument < 0 ∧ ferroNotSupported < 0 ∧ ferroInvalidState < 0 ∧
    ferroInvalidArgument ≠ ferroNotSupported ∧ ferroInvalidArgument ≠ ferroInvalidState ∧
    ferroNotSupported ≠ ferroInvalidState ∧
    gate true headlessMode = ferroNotSupported ∧
    gate false false = ferroInvalidState ∧
    (advanceStatus finite negative android headlessMode manualClock = ferroOk ↔
      (finite = true ∧ negative = false ∧ android = false ∧ headlessMode = true ∧ manualClock = true)) := by
  refine ⟨by decide, by decide, by decide, by decide, by decide, by decide, by simp [gate], by simp [gate], ?_⟩
  cases finite <;> cases negative <;> cases android <;> cases headlessMode <;> cases manualClock <;>
    decide

/-- The frame counter of a headless window (`headless_window_surface.rs`: `frames.fetch_add(1) + 1`)
    after `n` frames, and what `ferro_headless_render` returns for it: the number of the last frame,
    `0` before the first. -/
def frameNumberAfter (n : Nat) : Nat := n
def renderResult (lastFrame : Option Nat) : Nat := lastFrame.getD 0
def lastFrameAfter (n : Nat) : Option Nat := if n = 0 then none else some (frameNumberAfter n)

/-- `src/FerroUI.CApi/headless.rs` (L105-L112, L593-L599): `ferro_headless_render` returns `0`
    before the first frame and `1` for the first; every frame raises the number by one, so the
    numbers are strictly increasing and a frame that renders nothing new keeps the number. -/
theorem capi_headless_render_frame_numbers (n : Nat) :
    renderResult (lastFrameAfter 0) = 0 ∧
    renderResult (lastFrameAfter 1) = 1 ∧
    renderResult (lastFrameAfter (n + 1)) = renderResult (lastFrameAfter n) + 1 ∧
    renderResult (lastFrameAfter n) < renderResult (lastFrameAfter (n + 1)) := by
  unfold renderResult lastFrameAfter frameNumberAfter
  cases n <;> simp

/-- `ferro_headless_compare`: a tolerance outside `0..=255` is `FERRO_INVALID_ARGUMENT`; inside it
    the tolerance is the `u8` the comparison takes. -/
def compareTolerance (tolerance : Int) : Option Nat :=
  if tolerance < 0 ∨ 255 < tolerance then none else some tolerance.toNat

/-- The pointer actions of `ferro_headless_pointer` (`FERRO_HEADLESS_PRESS = 1`, `MOVE = 2`,
    `RELEASE = 3`, `CANCEL = 4` for touch): a move takes no button (`0`). -/
def pointerAccepted (action button : Int) : Bool :=
  if action = 1 ∨ action = 3 then true else if action = 2 then button = 0 else false

/-- `src/FerroUI.CApi/headless.rs` (L40-L49, L418-L434, L633-L647): the tolerance of a comparison
    is a byte or refused, the action codes are distinct, and a pointer call is accepted only for a
    press or release, or for a move without a button. -/
theorem capi_headless_compare_tolerance_and_pointer_actions (tolerance action button : Int) :
    (compareTolerance tolerance = none ↔ (tolerance < 0 ∨ 255 < tolerance)) ∧
    (∀ t, compareTolerance tolerance = some t → t ≤ 255) ∧
    ([1, 2, 3, 4] : List Int).Nodup ∧
    pointerAccepted 2 button = decide (button = 0) ∧
    (pointerAccepted action button = true → action = 1 ∨ action = 2 ∨ action = 3) := by
  refine ⟨?_, ?_, by decide, by simp [pointerAccepted], ?_⟩
  · unfold compareTolerance
    by_cases h : tolerance < 0 ∨ 255 < tolerance <;> simp [h]
  · intro t h
    unfold compareTolerance at h
    split at h
    · cases h
    · cases h; omega
  · unfold pointerAccepted
    intro h
    split at h
    · omega
    · split at h <;> simp_all

/-- Resolved headless text settings (`resolve_headless_text_settings`, #2428): deterministic
    outlines (`true`, contrast `some 0`, gamma `some 10`) remain the default; setting
    `FERROUI_TEXT_CONTRAST`/`FERROUI_TEXT_GAMMA` without explicit `FERROUI_TEXT_OUTLINES`
    switches to glyph masks (`false`); an explicit `ferro_headless_set_text` call wins over both. -/
def resolveHeadlessTextOutlines
    (explicitOutlines : Option Bool)
    (envOutlines : Option Bool)
    (envContrastOrGamma : Bool) : Bool :=
  match explicitOutlines with
  | some b => b
  | none =>
      match envOutlines with
      | some b => b
      | none => !envContrastOrGamma

/-- `src/FerroUI.CApi/headless.rs` (`ferro_headless_set_text`, `resolve_headless_text_settings`,
    #2428): determinism stays the default when nothing overrides it, env contrast/gamma switches
    to glyph masks unless outlines is explicitly set, and explicit C ABI config always takes
    precedence. -/
theorem capi_headless_text_precedence_and_deterministic_default
    (b : Bool) (envOutlines : Option Bool) (envContrastOrGamma : Bool) :
    resolveHeadlessTextOutlines none none false = true ∧
    resolveHeadlessTextOutlines none none true = false ∧
    resolveHeadlessTextOutlines none (some b) envContrastOrGamma = b ∧
    resolveHeadlessTextOutlines (some b) envOutlines envContrastOrGamma = b := by
  exact ⟨rfl, rfl, rfl, rfl⟩

end FerroLean.Src.FerroUICApi.HeadlessBridge
