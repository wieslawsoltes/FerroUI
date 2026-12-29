import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.Headless.FerroUIHeadlessVnc.ModuleFiles

/-- `src/Headless/FerroUI.Headless.Vnc/headless_vnc_server.rs`: headless_vnc_server.rs: slice containment invariant for exported module contracts. -/
theorem headless_vnc_server_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.Headless.FerroUIHeadlessVnc.ModuleFiles
