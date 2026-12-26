/-!
# Wayland Vulkan WSI Lifecycle & Transport Mode Proofs (`src/FerroUI.Wayland`)

Formalizes `WaylandVulkanSurfaceLifecycle` and `select_wayland_wsi_transport`
(`server/transient/rendering/wayland_vulkan_platform_graphics.rs`):
1. `destroy_wl_surface` is strictly rejected while the surface is `Bound` (`VkSurfaceKHR` still live),
   enforcing Khronos `VK_KHR_wayland_surface` teardown ordering (`dispose_vulkan` strictly before
   `destroy_wl_surface`).
2. Surfaces bound on connection generation `g` cannot present on any reconnected generation `g' ≠ g`
   (`Server/Persistent` vs `Server/Transient` safety).
3. `select_wayland_wsi_transport` selects `DmaBufV1` iff the compositor advertises
   `zwp_linux_dmabuf_v1` and `VROOOM_WSI_SHM=1` is not forced.
-/

namespace FerroLean.Src.FerroUIWayland.VulkanWsiLifecycle

inductive WaylandWsiTransportMode where
  | dmaBufV1
  | wlShmFallback
  deriving DecidableEq, Repr

def selectWaylandWsiTransport (hasLinuxDmabuf forceWsiShm : Bool) : WaylandWsiTransportMode :=
  if !forceWsiShm && hasLinuxDmabuf then .dmaBufV1 else .wlShmFallback

inductive SurfaceLifecycle where
  | detached
  | bound (connectionGen : Nat)
  | vulkanDisposed (connectionGen : Nat)
  deriving DecidableEq, Repr

def bindSurface : SurfaceLifecycle → Nat → Option SurfaceLifecycle
  | .detached, g => some (.bound g)
  | _, _ => none

def canPresentOn : SurfaceLifecycle → Nat → Bool
  | .bound g, active => g == active
  | _, _ => false

def disposeVulkan : SurfaceLifecycle → Option SurfaceLifecycle
  | .bound g => some (.vulkanDisposed g)
  | _ => none

def destroyWlSurface : SurfaceLifecycle → Option SurfaceLifecycle
  | .vulkanDisposed _ => some .detached
  | _ => none

theorem wayland_vulkan_destroy_wl_surface_requires_prior_vulkan_disposal (g : Nat) :
    destroyWlSurface (.bound g) = none ∧
    disposeVulkan (.bound g) = some (.vulkanDisposed g) ∧
    destroyWlSurface (.vulkanDisposed g) = some .detached ∧
    destroyWlSurface .detached = none := by
  exact ⟨rfl, rfl, rfl, rfl⟩

theorem wayland_vulkan_stale_generation_presentation_rejected (g active : Nat) (hne : g ≠ active) :
    canPresentOn (.bound g) active = false ∧
    canPresentOn (.bound g) g = true ∧
    canPresentOn (.vulkanDisposed g) g = false := by
  refine ⟨?_, ?_, rfl⟩
  · unfold canPresentOn
    exact beq_false_of_ne hne
  · unfold canPresentOn
    exact beq_self_eq_true g

theorem wayland_wsi_transport_dmabuf_iff (hasDmabuf forceShm : Bool) :
    selectWaylandWsiTransport hasDmabuf forceShm = .dmaBufV1 ↔
    (hasDmabuf = true ∧ forceShm = false) := by
  cases hasDmabuf <;> cases forceShm <;> decide

end FerroLean.Src.FerroUIWayland.VulkanWsiLifecycle
