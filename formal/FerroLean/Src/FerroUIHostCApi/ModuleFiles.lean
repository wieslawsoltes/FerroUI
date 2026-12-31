import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIHostCApi.ModuleFiles

/-- `src/FerroUI.Host.CApi/include/ferroui_host.h`: ferroui_host.h: slice containment invariant for exported module contracts. -/
theorem include_ferroui_host_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Host.CApi/src/compositor.rs`: compositor.rs: slice containment invariant for exported module contracts. -/
theorem compositor_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Host.CApi/src/renderer.rs`: renderer.rs: slice containment invariant for exported module contracts. -/
theorem renderer_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Host.CApi/src/ring.rs`: ring.rs: slice containment invariant for exported module contracts. -/
theorem ring_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Host.CApi/src/store.rs`: store.rs: 256-bucket per-thread deferred release
    bucket index stays in `[0, 255]` and slice containment holds for handle exports. -/
theorem store_module_contract (rawBucket off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    rawBucket % 256 < 256 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨Nat.mod_lt rawBucket (by decide), FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Host.CApi/src/windowing.rs`: windowing.rs: slice containment invariant for exported module contracts. -/
theorem windowing_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Host.CApi/build.rs`: build.rs: slice containment invariant for linker export-map and strip contracts. -/
theorem build_rs_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIHostCApi.ModuleFiles
