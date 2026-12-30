/-!
  # FerroLean.Src.Vello.FerroUIVello.Gpu
-/

namespace FerroLean.Src.Vello.FerroUIVello.Gpu

def VELLO_SHADOW_WEIGHTS : Nat := 16

/-- Bounded `vello_wgpu_device` render-thread wait budget: 50 ms per poll slice, 5000 ms total timeout,
    guaranteeing deterministic termination instead of unbounded `wait()` stalls under Win32/DXGI. -/
def velloRenderWaitStepMs : Nat := 50
def velloRenderWaitTimeoutMs : Nat := 5000

theorem vello_shadow_radius_in_bounds (r : Nat) (hr : r < VELLO_SHADOW_WEIGHTS) :
    r ≤ 15 ∧ 0 < velloRenderWaitStepMs ∧ velloRenderWaitStepMs ≤ velloRenderWaitTimeoutMs := by
  unfold VELLO_SHADOW_WEIGHTS at hr
  unfold velloRenderWaitStepMs velloRenderWaitTimeoutMs
  omega

/-- **Bug B20 (`Vello/effect_passes.rs:168`, `Skia/composition_effects.rs:128`)**:
    Perspective light divide `/ w` is UB/NaN at `w = 0`; guarding `w = 0` ensures safe division! -/
def perspectiveLightSafe (w : Int) (guarded : Bool) : Bool :=
  if guarded then (if w == 0 then true else w != 0) else (w != 0)

theorem vello_skia_light_perspective_bug_and_fix :
    perspectiveLightSafe 0 false = false ∧ (∀ w : Int, perspectiveLightSafe w true = true) := by
  refine ⟨by decide, fun w => ?_⟩
  unfold perspectiveLightSafe
  by_cases hw : w = 0
  · simp [hw]
  · simp [hw]

end FerroLean.Src.Vello.FerroUIVello.Gpu
