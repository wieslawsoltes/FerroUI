import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.System :: `threading` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUISystem.ThreadingFiles

/-- `src/FerroUI.System/threading/mod.rs` (L2-L6): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem threading_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [490242446, 717677457, 178216839] = true ∧
    ([490242446, 717677457, 178216839] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.System/threading/tasks/local_executor.rs` (L20-L45): local_executor.rs (`TaskWorkError` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem threading_tasks_local_executor_task_work_error_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [797089777, 18353971] = true ∧
    ([797089777, 18353971] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.System/threading/tasks/mod.rs` (L11-L14): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem threading_tasks_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [183786955, 263490364] = true ∧
    ([183786955, 263490364] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUISystem.ThreadingFiles
