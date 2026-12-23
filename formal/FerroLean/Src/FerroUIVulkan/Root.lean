/-!
  # FerroLean.Src.FerroUIVulkan.Root
-/

namespace FerroLean.Src.FerroUIVulkan.Root

/-- `Vulkan` `FrameRing` mod `FRAMES_IN_FLIGHT = 2` stays strictly in `{0, 1}` and alternates. -/
def vulkanNextFrame (cur : Nat) : Nat := (cur + 1) % 2

theorem vulkan_frame_ring_bounded_and_involution (cur : Nat) (h : cur < 2) :
    vulkanNextFrame cur < 2 ∧ vulkanNextFrame (vulkanNextFrame cur) = cur := by
  have hCases : cur = 0 ∨ cur = 1 := by omega
  rcases hCases with rfl | rfl <;> decide

/-- `Vulkan` `SwapchainState` (`0=Current < 1=Suboptimal < 2=OutOfDate`) join-semilattice monotonicity. -/
def vulkanStateJoin (a b : Nat) : Nat := max a b

theorem vulkan_swapchain_state_monotone (a b : Nat) :
    a ≤ vulkanStateJoin a b ∧ b ≤ vulkanStateJoin a b := by
  unfold vulkanStateJoin; omega

/-- `Vulkan` `SwapchainParameters` image count clamp: `minCount ≤ count ≤ maxCount` (when `maxCount > 0`). -/
def vulkanClampImageCount (minC maxC : Nat) : Nat :=
  let desired := minC + 1
  if maxC > 0 then min desired maxC else desired

theorem vulkan_swapchain_image_count_valid (minC maxC : Nat) (hOrd : maxC = 0 ∨ minC ≤ maxC) :
    let c := vulkanClampImageCount minC maxC
    minC ≤ c ∧ (maxC > 0 → c ≤ maxC) := by
  unfold vulkanClampImageCount
  dsimp only
  split <;> omega

/-- `src/FerroUI.Vulkan/offscreen.rs` (`OffscreenVulkanSurfaceView::create_render_target`, #2412):
    selects `0` (`VK_EXT_headless_surface` swapchain) when advertised, falling back to `1`
    (direct offscreen `VkImage` via `OffscreenVulkanImageTarget`) when unavailable. -/
def vulkanSelectOffscreenTarget (hasHeadlessExt : Bool) : Nat :=
  if hasHeadlessExt then 0 else 1

/-- Whether an offscreen Vulkan presentation mode (`0=Committed`, `1=Completed`, `2=Kept`)
    requires a host-side fence/queue wait after frame submission. -/
def vulkanOffscreenWaitsHost (presentation : Nat) : Bool :=
  decide (presentation ≠ 0)

theorem vulkan_offscreen_image_fallback_total_and_headless_preferred (hasHeadlessExt : Bool) :
    vulkanSelectOffscreenTarget true = 0 ∧
    vulkanSelectOffscreenTarget false = 1 ∧
    vulkanSelectOffscreenTarget true ≠ vulkanSelectOffscreenTarget false ∧
    vulkanSelectOffscreenTarget hasHeadlessExt ≤ 1 ∧
    vulkanOffscreenWaitsHost 0 = false ∧
    vulkanOffscreenWaitsHost 1 = true ∧
    vulkanOffscreenWaitsHost 2 = true := by
  cases hasHeadlessExt <;> decide

end FerroLean.Src.FerroUIVulkan.Root
