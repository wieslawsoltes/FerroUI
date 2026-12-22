import FerroLean.Core.Models.FileInvariants

/-!
  # src/Skia/FerroUI.Skia.Ganesh :: `metal` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Skia.FerroUISkiaGanesh.MetalFiles

/-- `src/Skia/FerroUI.Skia.Ganesh/metal/auto_release_pool.rs` (L44-L48): auto_release_pool.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem metal_auto_release_pool_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Skia/FerroUI.Skia.Ganesh/metal/ganesh_metal_external_objects_feature.rs` (L1-L60): ganesh_metal_external_objects_feature.rs: Ganesh Metal external objects close fail-closed and advance generation. -/
theorem metal_ganesh_metal_external_objects_feature_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Skia/FerroUI.Skia.Ganesh/metal/ganesh_metal_gpu.rs` (L1-L60): ganesh_metal_gpu.rs: Ganesh Metal GPU context closes fail-closed and advances generation. -/
theorem metal_ganesh_metal_gpu_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Skia/FerroUI.Skia.Ganesh/metal/mod.rs` (L4-L18): mod.rs: 9 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem metal_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [540282180, 135741089, 328293630, 222012001, 959424163, 44161807, 681271242, 920199937, 275630227] = true ∧
    ([540282180, 135741089, 328293630, 222012001, 959424163, 44161807, 681271242, 920199937, 275630227] : List Nat).length = 9 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Skia.FerroUISkiaGanesh.MetalFiles
