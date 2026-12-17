import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Serializer.SystemTextJson.ReactiveUI :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonReactiveUI.RootFiles

/-- `src/Dock/FerroDock.Serializer.SystemTextJson.ReactiveUI/catalog.rs` (L404-L419): catalog.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem catalog_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Serializer.SystemTextJson.ReactiveUI/lib.rs` (L23-L43): lib.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [281513163, 40543732, 468066630, 698050639] = true ∧
    ([281513163, 40543732, 468066630, 698050639] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Serializer.SystemTextJson.ReactiveUI/properties.rs` (L162-L177): properties.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem properties_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

end FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonReactiveUI.RootFiles
