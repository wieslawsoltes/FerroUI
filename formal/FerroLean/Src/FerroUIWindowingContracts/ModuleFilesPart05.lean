import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIWindowingContracts.ModuleFilesPart05

/-- `src/FerroUI.Windowing.Contracts/system_backdrops.rs`: system_backdrops.rs: slice containment invariant for exported module contracts. -/
theorem system_backdrops_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIWindowingContracts.ModuleFilesPart05
