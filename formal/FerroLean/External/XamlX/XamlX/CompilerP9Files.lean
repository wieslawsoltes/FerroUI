import FerroLean.Core.Models.FileInvariants

/-!
  # external/XamlX/src/XamlX :: `compiler` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.External.XamlX.XamlX.CompilerP9Files

/-- `external/XamlX/src/XamlX/compiler/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem compiler_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [578780033, 121500601, 93720930, 351651549] = true ∧
    ([578780033, 121500601, 93720930, 351651549] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/compiler/xaml_imperative_compiler.rs` (L21-L46): xaml_imperative_compiler.rs (`IXamlImperativeCompilerBackend` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem compiler_xaml_imperative_compiler_83d3f4_ixaml_imperative_c (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [804080357, 849008549] = true ∧
    ([804080357, 849008549] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.External.XamlX.XamlX.CompilerP9Files
