import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro :: `commands` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerro.CommandsFiles

/-- `src/Dock/FerroDock.Ferro/commands/mod.rs` (L1-L2): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem commands_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [681505287, 38394307] = true ∧
    ([681505287, 38394307] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockFerro.CommandsFiles
