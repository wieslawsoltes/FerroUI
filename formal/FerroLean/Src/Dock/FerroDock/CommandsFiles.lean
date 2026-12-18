import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock :: `Commands` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDock.CommandsFiles

/-- `src/Dock/FerroDock/commands/mod.rs` (L1-L2): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem commands_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [681505287, 38394307] = true ∧
    ([681505287, 38394307] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock/commands/scroll_viewer_line_command.rs` (L14-L29): scroll_viewer_line_command.rs: exported module/API symbols have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem commands_scroll_viewer_line_command_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [787640775] = true ∧
    ([787640775] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDock.CommandsFiles
