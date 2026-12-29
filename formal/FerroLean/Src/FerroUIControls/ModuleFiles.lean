import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIControls.ModuleFiles

/-- `src/FerroUI.Controls/automation/accessibility_adapter.rs`: accessibility_adapter.rs: slice containment invariant for exported module contracts. -/
theorem automation_accessibility_adapter_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIControls.ModuleFiles
