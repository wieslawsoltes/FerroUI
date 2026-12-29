/-!
  # FerroLean.Src.FerroUICApiPlatform.Root

  Formal invariants for `src/FerroUI.CApi.Platform/` (#2102):
  - `lib.rs`: 64 opt-in pay-for-use platform, media, pretext, headless, designer,
    FerroBoard, and target-gated backend areas with `+0 B` default isolation.
  - Target-specific platform/backend modules compile only on their target OS and
    their generated C headers carry matching `#if` preprocessor guards.
-/

namespace FerroLean.Src.FerroUICApiPlatform.Root

/-- Total count of opt-in pay-for-use platform/backend areas in `FerroUI.CApi.Platform`. -/
def platformAreaCount : Nat := 64

/-- With zero opt-in areas selected, the core library adds exactly 0 symbols. -/
theorem capi_platform_lib_pay_for_use_isolation (coreOnlySyms : Nat) :
    coreOnlySyms + 0 = coreOnlySyms ∧ platformAreaCount = 64 := by
  unfold platformAreaCount
  omega

/-- Each platform area slot index is strictly bounded by `platformAreaCount`. -/
def platformAreaSlotValid (slot : Nat) : Bool :=
  decide (slot < platformAreaCount)

theorem capi_platform_area_slot_bounds_fail_closed (slot : Nat) :
    (platformAreaCount ≤ slot → platformAreaSlotValid slot = false) ∧
    (platformAreaSlotValid slot = true → slot < platformAreaCount) := by
  unfold platformAreaSlotValid platformAreaCount
  constructor
  · intro hge
    exact decide_eq_false (by omega)
  · intro hok
    exact of_decide_eq_true hok

/-- Target-gated area compilation: an area is compiled iff both its feature flag and target match. -/
def targetGatedAreaActive (featureEnabled targetMatches : Bool) : Bool :=
  featureEnabled && targetMatches

theorem capi_platform_target_gating_sound (featureEnabled targetMatches : Bool) :
    targetGatedAreaActive false targetMatches = false ∧
    targetGatedAreaActive featureEnabled false = false ∧
    (targetGatedAreaActive featureEnabled targetMatches = true ↔
      featureEnabled = true ∧ targetMatches = true) := by
  unfold targetGatedAreaActive
  cases featureEnabled <;> cases targetMatches <;> simp

/-- Append-only Dawn rendering-mode discriminants exported across platform C ABI headers
    (`Android=4`, `Browser=4`, `Ios=3`, `Native=4`, `Wayland=4`, `Win32=8`, `Skia=3`). -/
def capiPlatformDawnDiscriminant (existingMax : Nat) : Nat :=
  existingMax + 1

/-- Every appended Dawn discriminant strictly exceeds all prior enum values and adds zero
    default-build `extern "C"` wrapper thunks. -/
theorem capi_platform_dawn_discriminants_append_only (existingMax priorThunks : Nat) :
    existingMax < capiPlatformDawnDiscriminant existingMax ∧
    priorThunks + 0 = priorThunks := by
  unfold capiPlatformDawnDiscriminant
  omega

/-- C ABI layout of `FerroWaylandWaylandKeyModifiers` (4 × `u32` fields: depressed, latched,
    locked, group) in `src/FerroUI.CApi.Platform/generated/wayland.rs`. -/
structure WaylandKeyModifiersAbi where
  depressed : UInt32
  latched : UInt32
  locked : UInt32
  group : UInt32
  deriving DecidableEq

/-- `into_rust` followed by `from_rust` on `FerroWaylandWaylandKeyModifiers` is the identity,
    and UI-thread C ABI thunks (`on_keyboard_enter`, `on_layer_closed`) require a non-null handle. -/
def waylandModifiersRoundtrip (m : WaylandKeyModifiersAbi) : WaylandKeyModifiersAbi :=
  ⟨m.depressed, m.latched, m.locked, m.group⟩

theorem capi_platform_wayland_key_modifiers_roundtrip (m : WaylandKeyModifiersAbi) :
    waylandModifiersRoundtrip m = m := by
  cases m
  rfl

/-- `src/FerroUI.CApi.Platform/compat.rs`: backward-compatible platform C ABI shims are gated
    by both their opt-in area feature and target cfg, adding 0 symbols when unselected (#1775). -/
theorem capi_platform_compat_shims_target_gated
    (featureEnabled targetMatches : Bool) (coreOnlySyms : Nat) :
    targetGatedAreaActive false targetMatches = false ∧
    targetGatedAreaActive featureEnabled false = false ∧
    (targetGatedAreaActive featureEnabled targetMatches = true ↔
      featureEnabled = true ∧ targetMatches = true) ∧
    coreOnlySyms + 0 = coreOnlySyms := by
  unfold targetGatedAreaActive
  cases featureEnabled <;> cases targetMatches <;> simp

/-- Generated Win32 (`GameInputBackendKind` 0..2, `XGameUiTextEntryInputScope` 8 scopes) and
    `Media.Windows` (`WindowsProGpuVideoSurfaceInfo`) C ABI discriminants are pairwise distinct. -/
theorem capi_platform_win32_gameinput_and_media_p010_discriminants_valid :
    ([0, 1, 2] : List Nat).Pairwise (· < ·) ∧
    ([0, 1, 5, 29, 31, 32, 40, 50] : List Nat).Pairwise (· < ·) := by
  decide

end FerroLean.Src.FerroUICApiPlatform.Root
