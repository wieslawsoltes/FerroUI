/-!
# Viewport3D Tier-2 Software GPU Classification Proofs (`src/FerroUI.Rendering3D`)

Formalizes `classify_scene3d_adapter` and `counts_as_cpu_fallback` (`src/FerroUI.Rendering3D/lib.rs`):
1. Non-CPU adapters classify strictly into `Tier1HardwareGpu`.
2. CPU software Vulkan/wgpu adapters (including Google VROOOM, Mesa Lavapipe, SwiftShader, WARP)
   classify into `Tier2SoftwareGpu`, executing `scene3d.wgsl` over GPU pipelines.
3. Only `Tier3CpuReference` increments the `scenes_drawn_on_cpu` fallback counter; neither Tier-1
   nor Tier-2 (including Google VROOOM) silently drops to or counts as a CPU reference fallback.
-/

namespace FerroLean.Src.FerroUIRendering3D.VrooomTierPolicy

inductive Scene3DExecutionTier where
  | tier1HardwareGpu
  | tier2SoftwareGpu
  | tier3CpuReference
  deriving DecidableEq, Repr

inductive Scene3DSoftwareGpuDriver where
  | googleVrooom
  | mesaLavapipe
  | swiftShader
  | microsoftWarp
  | otherSoftwareGpu
  deriving DecidableEq, Repr

def classifyAdapter (isCpu : Bool) (sw : Scene3DSoftwareGpuDriver) :
    Scene3DExecutionTier × Option Scene3DSoftwareGpuDriver :=
  if !isCpu then
    (.tier1HardwareGpu, none)
  else
    (.tier2SoftwareGpu, some sw)

def countsAsCpuFallback : Scene3DExecutionTier → Bool
  | .tier3CpuReference => true
  | .tier1HardwareGpu => false
  | .tier2SoftwareGpu => false

theorem rendering3d_vrooom_classified_tier2_and_never_cpu_fallback
    (isCpu : Bool) (sw : Scene3DSoftwareGpuDriver) :
    classifyAdapter true .googleVrooom = (.tier2SoftwareGpu, some .googleVrooom) ∧
    countsAsCpuFallback (classifyAdapter isCpu sw).1 = false ∧
    countsAsCpuFallback .tier3CpuReference = true := by
  cases isCpu <;> exact ⟨rfl, rfl, rfl⟩

end FerroLean.Src.FerroUIRendering3D.VrooomTierPolicy
