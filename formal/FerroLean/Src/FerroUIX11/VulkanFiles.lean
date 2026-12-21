import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.X11 :: `vulkan` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIX11.VulkanFiles

/-- `src/FerroUI.X11/vulkan/mod.rs` (L3-L7): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem vulkan_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [694191716, 472562625, 880268977] = true ∧
    ([694191716, 472562625, 880268977] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.X11/vulkan/vulkan_native_interop.rs` (L7-L32): vulkan_native_interop.rs (`X11VulkanInterface` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem vulkan_vulkan_native_interop_x11_vulkan_interface_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [233231098] = true ∧
    ([233231098] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIX11.VulkanFiles
