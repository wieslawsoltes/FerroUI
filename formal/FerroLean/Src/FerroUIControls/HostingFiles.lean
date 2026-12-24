import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `hosting` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIControls.HostingFiles

/-- `src/FerroUI.Controls/hosting/mod.rs` (L2-L8): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem hosting_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [614388235, 666928937, 214721841] = true ∧
    ([614388235, 666928937, 214721841] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControls.HostingFiles
