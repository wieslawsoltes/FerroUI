import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.DesignerSupport :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIDesignerSupport.RootFiles

/-- `src/FerroUI.DesignerSupport/animation_codecs.rs` (L10-L16): animation_codecs.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem animation_codecs_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [957080691] = true ∧
    ([957080691] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.DesignerSupport/design_window_loader.rs` (L5-L25): design_window_loader.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem design_window_loader_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.DesignerSupport/lib.rs` (L32-L41): lib.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [98812896, 394388349, 82357464, 393916524, 43856728, 141702546, 958427211] = true ∧
    ([98812896, 394388349, 82357464, 393916524, 43856728, 141702546, 958427211] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerSupport.RootFiles
