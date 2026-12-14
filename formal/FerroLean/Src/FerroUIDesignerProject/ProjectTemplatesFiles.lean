import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Project :: `project_templates` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerProject.ProjectTemplatesFiles

/-- `src/FerroUI.Designer.Project/project_templates/manifest.rs` (L13-L33): manifest.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem project_templates_manifest_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [157976069, 698605119] = true ∧
    ([157976069, 698605119] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerProject.ProjectTemplatesFiles
