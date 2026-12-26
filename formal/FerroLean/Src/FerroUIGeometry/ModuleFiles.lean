import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIGeometry.ModuleFiles

/-- `src/FerroUI.Geometry/ltrb_rect.rs`: ltrb_rect.rs: slice containment invariant for exported module contracts. -/
theorem ltrb_rect_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Geometry/surface_orientation.rs`: surface_orientation.rs: slice containment invariant for exported module contracts. -/
theorem surface_orientation_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIGeometry.ModuleFiles
