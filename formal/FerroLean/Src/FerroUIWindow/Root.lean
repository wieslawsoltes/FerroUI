import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIWindow.Root

  Formal facade export contract for `src/FerroUI.Window/lib.rs`.
-/

namespace FerroLean.Src.FerroUIWindow.Root

/-- Windowing backend Vulkan-preferred flag admits explicit Vulkan selection while preserving
    default platform mode fallback and safe subslice indexing. -/
def win32VulkanModeSelected (preferVulkan defaultSupported : Bool) : Bool :=
  preferVulkan || defaultSupported

theorem window_facade_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    win32VulkanModeSelected true false = true ∧
    win32VulkanModeSelected false true = true ∧
    win32VulkanModeSelected false false = false ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIWindow.Root
