import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIBase.ModuleFiles

/-- `src/FerroUI.Base/markup_types/windowing_contracts.rs`: windowing_contracts.rs: slice containment invariant for exported module contracts. -/
theorem markup_types_windowing_contracts_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2


/-- `src/FerroUI.Base/rendering/composition/ui_bridge.rs`: ui_bridge.rs: slice containment invariant for exported module contracts. -/
theorem rendering_composition_ui_bridge_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIBase.ModuleFiles
