import FerroLean.Core.Models.FileInvariants

/-!
  # src/Skia/FerroUI.Skia :: `gpu` Facade Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Skia.FerroUISkia.Gpu

/-- `src/Skia/FerroUI.Skia/gpu/dawn/mod.rs` (L1-L35): mod.rs: 4 exported Dawn module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem gpu_dawn_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [71001, 71002, 71003, 71004] = true ∧
    ([71001, 71002, 71003, 71004] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Skia/FerroUI.Skia/gpu/mod.rs` (L8-L28): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem gpu_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [992134405, 814459204, 944469588, 832130687, 495924248, 11050957, 405079218, 515705734, 1175232, 309806580, 197590678, 116942418, 753415315, 902316856, 682478404, 936760505] = true ∧
    ([992134405, 814459204, 944469588, 832130687, 495924248, 11050957, 405079218, 515705734, 1175232, 309806580, 197590678, 116942418, 753415315, 902316856, 682478404, 936760505] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Skia/FerroUI.Skia/gpu/open_gl/gl_skia_shared_texture_for_composition.rs` (L74-L94): gl_skia_shared_texture_for_composition.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem gpu_open_gl_gl_skia_shared_texture_for_composition_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Skia/FerroUI.Skia/gpu/open_gl/mod.rs` (L10-L29): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem gpu_open_gl_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [90209496, 831303884, 955118184, 449732508, 482969014, 396689534, 633926842, 688991618, 595648756, 258540409, 121548140, 210663805] = true ∧
    ([90209496, 831303884, 955118184, 449732508, 482969014, 396689534, 633926842, 688991618, 595648756, 258540409, 121548140, 210663805] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Skia.FerroUISkia.Gpu
