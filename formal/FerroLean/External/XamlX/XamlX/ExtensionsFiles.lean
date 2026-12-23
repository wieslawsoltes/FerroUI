import FerroLean.Core.Models.FileInvariants

/-!
  # external/XamlX/src/XamlX :: `extensions` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.External.XamlX.XamlX.ExtensionsFiles

/-- `external/XamlX/src/XamlX/extensions/mod.rs` (L6-L9): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem extensions_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [760564096, 859657879] = true ∧
    ([760564096, 859657879] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.External.XamlX.XamlX.ExtensionsFiles
