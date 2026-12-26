/-!
# ProGPU.Rust Safe VROOOM Adapter Selection & Telemetry Proofs (`src/ProGPU/FerroUI.ProGPU.Rust`)

Formalizes `ProGpuRustDevice::create_headless` adapter selection routing (`device.rs`):
1. Hardware GPUs strictly outrank CPU adapters under `Auto` (`forceFallback = false`).
2. `DisallowSoftware` rejects CPU adapters (`none`).
3. Software presentation telemetry is strictly disjoint from hardware qualification.
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.VrooomPolicy

inductive RustAdapterTier where
  | discreteGpu
  | integratedGpu
  | virtualGpu
  | cpuVrooom
  | cpuLavapipe
  deriving DecidableEq, Repr

def rustAdapterScore (forceFallback disallowSoftware preferLavapipe : Bool) : RustAdapterTier → Option Nat
  | .discreteGpu => if forceFallback then none else some 0
  | .integratedGpu => if forceFallback then none else some 1
  | .virtualGpu => if forceFallback then none else some 2
  | .cpuVrooom =>
    if disallowSoftware then none
    else some (if preferLavapipe then 11 else 10)
  | .cpuLavapipe =>
    if disallowSoftware then none
    else some (if preferLavapipe then 10 else 11)

def isHardwareAdapter : RustAdapterTier → Bool
  | .discreteGpu => true
  | .integratedGpu => true
  | .virtualGpu => true
  | .cpuVrooom => false
  | .cpuLavapipe => false

theorem progpu_rust_adapter_policy_strict_order_and_telemetry_disjoint :
    rustAdapterScore false false false .discreteGpu = some 0 ∧
    rustAdapterScore false false false .cpuVrooom = some 10 ∧
    rustAdapterScore false false false .cpuLavapipe = some 11 ∧
    rustAdapterScore false true false .cpuVrooom = none ∧
    rustAdapterScore true false false .discreteGpu = none ∧
    isHardwareAdapter .cpuVrooom = false ∧
    isHardwareAdapter .cpuLavapipe = false ∧
    isHardwareAdapter .discreteGpu = true := by
  decide

end FerroLean.Src.ProGPU.FerroUIProGPURust.VrooomPolicy
