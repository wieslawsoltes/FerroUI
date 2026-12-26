import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.Browser.FerroUIBrowser.ModuleFiles

/-- `src/Browser/FerroUI.Browser/browser_options.rs`: browser_options.rs: slice containment invariant for exported module contracts. -/
theorem browser_options_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.Browser.FerroUIBrowser.ModuleFiles
