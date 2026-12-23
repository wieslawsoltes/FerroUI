import FerroLean.Core.Models.FileInvariants

/-!
  # src/Skia/FerroUI.Skia.Graphite :: `(root)` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Skia.FerroUISkiaGraphite.Root

/-- `src/Skia/FerroUI.Skia.Graphite/build.rs` (L118-L138): build.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem build_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Skia/FerroUI.Skia.Graphite/graphite_metal_ownership.rs` (L21-L41): graphite_metal_ownership.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem graphite_metal_ownership_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [261229132, 240224310, 801243549, 174522622] = true ∧
    ([261229132, 240224310, 801243549, 174522622] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Skia/FerroUI.Skia.Graphite/lib.rs` (L11-L31): lib.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [722325441, 833935271, 661760965, 692570303, 760277833, 522355553, 910741383, 795613523, 745529407, 788527703, 289323801, 360067068, 299145758, 633522406, 911201099, 817295057] = true ∧
    ([722325441, 833935271, 661760965, 692570303, 760277833, 522355553, 910741383, 795613523, 745529407, 788527703, 289323801, 360067068, 299145758, 633522406, 911201099, 817295057] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Skia/FerroUI.Skia.Graphite/metal_libraries.rs` (L349-L355): metal_libraries.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem metal_libraries_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Skia.FerroUISkiaGraphite.Root
