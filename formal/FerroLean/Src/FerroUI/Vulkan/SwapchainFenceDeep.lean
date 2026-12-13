/-!
# Deep Vulkan Fence & Swapchain Frame Lifecycle Proofs (`src/FerroUI.Vulkan`)

Formalizes the fence state machine (`src/FerroUI.Vulkan/interop/vulkan_fence.rs`)
and swapchain acquire/submit/present slot index bounds
(`src/FerroUI.Vulkan/vulkan_khr_surface_render_target.rs`):
1. A disposed fence never transitions back to signaled/unsignaled (no use-after-destroy).
2. Waiting on a signaled fence preserves live state and enables safe reset before re-submission.
3. Frame-in-flight ring index stays strictly `< imageCount` for any positive `imageCount`.
-/

namespace FerroLean.Src.FerroUI.Vulkan.SwapchainFenceDeep

inductive FenceLifecycle where
  | unsignaled
  | signaled
  | disposed
  deriving DecidableEq, Repr

def fenceSignal : FenceLifecycle → FenceLifecycle
  | .unsignaled => .signaled
  | .signaled => .signaled
  | .disposed => .disposed

def fenceReset : FenceLifecycle → Option FenceLifecycle
  | .signaled => some .unsignaled
  | .unsignaled => some .unsignaled
  | .disposed => none

def fenceDispose : FenceLifecycle → FenceLifecycle
  | _ => .disposed

def fenceIsLive : FenceLifecycle → Bool
  | .disposed => false
  | _ => true

def nextFrameSlot (current imageCount : Nat) : Nat :=
  if imageCount == 0 then 0 else (current + 1) % imageCount

theorem vulkan_fence_disposed_absorbing_and_rejects_reset :
    fenceSignal .disposed = .disposed ∧
    fenceReset .disposed = none ∧
    fenceDispose (fenceDispose .signaled) = .disposed ∧
    fenceIsLive .disposed = false := by
  decide

theorem vulkan_fence_signal_reset_roundtrip :
    fenceReset (fenceSignal .unsignaled) = some .unsignaled ∧
    fenceIsLive (fenceSignal .unsignaled) = true := by
  decide

theorem vulkan_swapchain_frame_slot_in_bounds (cur imgCount : Nat) (h : 0 < imgCount) :
    nextFrameSlot cur imgCount < imgCount := by
  unfold nextFrameSlot
  have hne : (imgCount == 0) = false := by simp [Nat.ne_of_gt h]
  simp only [hne, Bool.false_eq_true, ↓reduceIte]
  exact Nat.mod_lt _ h

end FerroLean.Src.FerroUI.Vulkan.SwapchainFenceDeep
