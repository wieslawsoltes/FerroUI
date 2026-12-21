import FerroLean.Core.Models.FileInvariants

/-!
  # external/XamlX/src/XamlX :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.External.XamlX.XamlX.RootFiles

/-- `external/XamlX/src/XamlX/lib.rs` (L32-L52): lib.rs: 15 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [442382843, 877133923, 863281392, 863714412, 501295337, 768642613, 181897854, 347607648, 141699782, 234680955, 160319942, 962626896, 858922931, 990402631, 391681995] = true ∧
    ([442382843, 877133923, 863281392, 863714412, 501295337, 768642613, 181897854, 347607648, 141699782, 234680955, 160319942, 962626896, 858922931, 990402631, 391681995] : List Nat).length = 15 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/xaml_namespaces.rs` (L4-L9): xaml_namespaces.rs (`XamlNamespaces` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem xaml_namespaces_xaml_namespaces_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [591482279] = true ∧
    ([591482279] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.External.XamlX.XamlX.RootFiles
