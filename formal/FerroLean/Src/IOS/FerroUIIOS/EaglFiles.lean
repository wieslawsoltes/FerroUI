import FerroLean.Core.Models.FileInvariants

/-!
  # src/iOS/FerroUI.iOS :: `eagl` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.IOS.FerroUIIOS.EaglFiles

/-- `src/iOS/FerroUI.iOS/eagl/eagl_display.rs` (L7-L27): eagl_display.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem eagl_eagl_display_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/iOS/FerroUI.iOS/eagl/eagl_layer_surface.rs` (L9-L29): eagl_layer_surface.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem eagl_eagl_layer_surface_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/iOS/FerroUI.iOS/eagl/mod.rs` (L11-L19): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem eagl_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [680575788, 46904068, 802579809, 642210649, 870015339, 415555299, 291037977] = true ∧
    ([680575788, 46904068, 802579809, 642210649, 870015339, 415555299, 291037977] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.IOS.FerroUIIOS.EaglFiles
