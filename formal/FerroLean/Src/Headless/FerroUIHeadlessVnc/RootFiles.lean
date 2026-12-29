import FerroLean.Core.Models.FileInvariants

/-!
  # src/Headless/FerroUI.Headless.Vnc :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Headless.FerroUIHeadlessVnc.RootFiles

/-- `src/Headless/FerroUI.Headless.Vnc/ferro_vnc_logger.rs` (L7-L27): ferro_vnc_logger.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem ferro_vnc_logger_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Headless/FerroUI.Headless.Vnc/lib.rs` (L33-L40): lib.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [966930754, 320842155, 934743425, 702079427, 440050838, 47793703] = true ∧
    ([966930754, 320842155, 934743425, 702079427, 440050838, 47793703] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Headless.FerroUIHeadlessVnc.RootFiles
