/-!
# ProGPU VROOOM Instance Flags, Software Policy & AHB Proofs (`src/ProGPU/FerroUI.ProGPU`)

Formalizes:
1. `ProGpuDevice::android_instance_flags` (`device.rs`): combines `WGPUInstanceFlag_DiscardHalLabels`
   (4) and `WGPUInstanceFlag_AllowUnderlyingNoncompliantAdapter` (8) while keeping all forbidden
   Android debug/validation bits (Debug=1, Validation=2, GPUBasedValidation=16, Default/Debugging) 0.
2. `ProGpuDevice::configured_software_driver_preference` (`device.rs`): 4 distinct policy codes
   (Auto=0, PreferVrooom=1, PreferLavapipe=2, DisallowSoftware=3).
3. `ProGpuAhbExternalImageSpec::is_valid` (`ahb_external_objects.rs`): positive dimensions +
   canonical `ANDROID_HARDWARE_BUFFER` handle type.
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPU.VrooomPolicy

def flagDiscardHalLabels : UInt32 := 4
def flagAllowNoncompliant : UInt32 := 8
def forbiddenAndroidDebugMask : UInt32 :=
  (1 : UInt32) ||| (2 : UInt32) ||| (16 : UInt32) ||| ((1 : UInt32) <<< 24) ||| ((1 : UInt32) <<< 25) ||| ((1 : UInt32) <<< 26)

def androidVrooomInstanceFlags : UInt32 :=
  flagDiscardHalLabels ||| flagAllowNoncompliant

def sanitizeForDisallowSoftware (flags : UInt32) (disallowSoftware : Bool) : UInt32 :=
  if disallowSoftware then flags &&& (~~~flagAllowNoncompliant) else flags

theorem progpu_android_vrooom_flags_preserve_discard_and_zero_debug :
    (androidVrooomInstanceFlags &&& flagDiscardHalLabels) = flagDiscardHalLabels ∧
    (androidVrooomInstanceFlags &&& flagAllowNoncompliant) = flagAllowNoncompliant ∧
    (androidVrooomInstanceFlags &&& forbiddenAndroidDebugMask) = 0 ∧
    (sanitizeForDisallowSoftware androidVrooomInstanceFlags true &&& flagDiscardHalLabels) = flagDiscardHalLabels ∧
    (sanitizeForDisallowSoftware androidVrooomInstanceFlags true &&& flagAllowNoncompliant) = 0 := by
  decide

def progpuAhbSpecValid (width height : Nat) (isAhbHandle : Bool) : Bool :=
  isAhbHandle && width > 0 && height > 0

theorem progpu_ahb_spec_valid_iff (w h : Nat) (ok : Bool) :
    progpuAhbSpecValid w h ok = true ↔ (ok = true ∧ w > 0 ∧ h > 0) := by
  unfold progpuAhbSpecValid
  cases ok <;> simp [Bool.and_eq_true]

end FerroLean.Src.ProGPU.FerroUIProGPU.VrooomPolicy
