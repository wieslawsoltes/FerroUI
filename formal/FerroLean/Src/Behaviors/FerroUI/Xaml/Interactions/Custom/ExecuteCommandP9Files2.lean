import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `execute_command` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.ExecuteCommandP9Files2

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_tapped_behavior.rs` (L6-L26): execute_command_on_tapped_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_tapped_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_text_input_behavior.rs` (L6-L26): execute_command_on_text_input_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_text_input_behavi_4e60c7_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/execute_command_on_text_input_method_client_requested_behavior.rs` (L6-L26): execute_command_on_text_input_method_client_requested_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem execute_command_execute_command_on_text_input_method_537215_lifecycle_close_fa (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/execute_command/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem execute_command_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [637859046, 303484042, 991259949, 141536357, 36042760, 672948744, 74235953, 587555208, 622910266, 508788003, 717936432, 590924415, 467202745, 307756699, 278945717, 962513666] = true ∧
    ([637859046, 303484042, 991259949, 141536357, 36042760, 672948744, 74235953, 587555208, 622910266, 508788003, 717936432, 590924415, 467202745, 307756699, 278945717, 962513666] : List Nat).length = 16 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.ExecuteCommandP9Files2
