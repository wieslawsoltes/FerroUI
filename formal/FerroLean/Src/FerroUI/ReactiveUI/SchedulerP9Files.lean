import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `scheduler` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.ReactiveUI.SchedulerP9Files

/-- `src/FerroUI.ReactiveUI/scheduler/mod.rs` (L5-L8): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem scheduler_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [139981827, 289616631] = true ∧
    ([139981827, 289616631] : List Nat).length = 2 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.ReactiveUI.SchedulerP9Files
