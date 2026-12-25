/-!
# Vello Software Vulkan Adapter Ranking, Limit Clamping & AHB Proofs (`src/Vello/FerroUI.Vello`)

Formalizes:
1. `rank_vello_wgpu_adapter` (`gpu/vello_wgpu_device.rs`): hardware GPUs strictly precede CPU
   software Vulkan adapters, and Google VROOOM precedes Lavapipe when no Lavapipe override is set.
2. `clamp_limits_to_adapter` (`gpu/vello_wgpu_device.rs`): clamped device limits never exceed the
   adapter's advertised limits (preventing VROOOM `max_color_attachments = 5` / fragment storage
   buffer limit mismatches).
3. `VelloAhbExternalImageSpec::is_valid` (`gpu/ahb_external_objects.rs`): accepts only positive
   dimensions with the canonical `ANDROID_HARDWARE_BUFFER` handle type.
-/

namespace FerroLean.Src.Vello.FerroUIVello.VrooomAdapterPolicy

inductive AdapterKind where
  | discreteGpu
  | integratedGpu
  | virtualGpu
  | otherGpu
  | cpuVrooom
  | cpuLavapipe
  | cpuOther
  deriving DecidableEq, Repr

def velloAdapterRank (preferLavapipe : Bool) : AdapterKind → Nat
  | .discreteGpu => 0
  | .integratedGpu => 1
  | .virtualGpu => 2
  | .otherGpu => 3
  | .cpuVrooom => if preferLavapipe then 11 else 10
  | .cpuLavapipe => if preferLavapipe then 10 else 11
  | .cpuOther => 12

def clampLimit (requested adapterMax : Nat) : Nat :=
  Nat.min requested adapterMax

theorem vello_adapter_ranking_hardware_precedes_vrooom_and_lavapipe :
    (∀ pref, velloAdapterRank pref .discreteGpu < velloAdapterRank pref .cpuVrooom) ∧
    (∀ pref, velloAdapterRank pref .integratedGpu < velloAdapterRank pref .cpuVrooom) ∧
    velloAdapterRank false .cpuVrooom < velloAdapterRank false .cpuLavapipe ∧
    velloAdapterRank true .cpuLavapipe < velloAdapterRank true .cpuVrooom := by
  refine ⟨?_, ?_, by decide, by decide⟩
  · intro pref; cases pref <;> decide
  · intro pref; cases pref <;> decide

theorem vello_clamp_limit_within_adapter_bound (requested adapterMax : Nat) :
    clampLimit requested adapterMax ≤ adapterMax ∧
    clampLimit requested adapterMax ≤ requested := by
  unfold clampLimit
  exact ⟨Nat.min_le_right requested adapterMax, Nat.min_le_left requested adapterMax⟩

def ahbSpecValid (width height : Nat) (isAhbHandle : Bool) : Bool :=
  isAhbHandle && width > 0 && height > 0

theorem vello_ahb_spec_requires_positive_extent_and_ahb_handle (w h : Nat) (ok : Bool) :
    ahbSpecValid w h ok = true ↔ (ok = true ∧ w > 0 ∧ h > 0) := by
  unfold ahbSpecValid
  cases ok <;> simp [Bool.and_eq_true]

end FerroLean.Src.Vello.FerroUIVello.VrooomAdapterPolicy
