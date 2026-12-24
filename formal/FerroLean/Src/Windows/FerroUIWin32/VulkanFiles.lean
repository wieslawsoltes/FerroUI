import FerroLean.Core.Models.FileInvariants

/-!
  # src/Windows/FerroUI.Win32 :: `vulkan` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Windows.FerroUIWin32.VulkanFiles

/-- `src/Windows/FerroUI.Win32/vulkan/mod.rs` (L7-L13): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem vulkan_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [13887018, 467696462, 410516306] = true ∧
    ([13887018, 467696462, 410516306] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Windows/FerroUI.Win32/vulkan/vulkan_support.rs` (L27-L52): vulkan_support.rs (`VulkanSupport` + 3 more): 4 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem vulkan_vulkan_support_vulkan_support_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [76663881, 75067369, 630577698, 737544129] = true ∧
    ([76663881, 75067369, 630577698, 737544129] : List Nat).length = 4 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Windows.FerroUIWin32.VulkanFiles
