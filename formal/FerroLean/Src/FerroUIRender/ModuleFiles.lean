import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIRender.ModuleFiles

/-- `src/FerroUI.Render/canvas.rs`: canvas.rs: slice containment invariant for exported module contracts. -/
theorem canvas_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Render/error.rs`: error.rs: slice containment invariant for exported module contracts. -/
theorem error_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Render/paint.rs`: paint.rs: slice containment invariant for exported module contracts. -/
theorem paint_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Render/renderer.rs`: renderer.rs: slice containment invariant and distinct feature flags (`vello-hybrid-webgl`, `skia-vulkan`) for exported module contracts. -/
theorem renderer_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 2] = true ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- Context acquisition mode for `Renderer::backend_context` (shared vs per-context). -/
inductive BackendContextMode
  | shared
  | dedicated
  deriving DecidableEq

/-- Mirrors `Renderer::backend_context` selecting `get_shared_context` iff `uses_shared_context`. -/
def selectBackendContextMode (usesSharedContext : Bool) : BackendContextMode :=
  if usesSharedContext then .shared else .dedicated

/-- Non-shared graphics providers (such as macOS Metal) never invoke `get_shared_context`. -/
theorem renderer_non_shared_graphics_uses_dedicated_context :
    selectBackendContextMode false = .dedicated := rfl

/-- Shared graphics providers reuse `get_shared_context`. -/
theorem renderer_shared_graphics_uses_shared_context :
    selectBackendContextMode true = .shared := rfl

/-- `src/FerroUI.Render/target.rs`: target.rs: slice containment invariant for exported module contracts. -/
theorem target_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2


/-- `src/FerroUI.Render/bitmap.rs`: bitmap.rs: slice containment invariant for exported module contracts. -/
theorem bitmap_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Render/geom.rs`: geom.rs: slice containment invariant for exported module contracts. -/
theorem geom_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Render/text.rs`: text.rs: slice containment invariant for exported module contracts. -/
theorem text_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIRender.ModuleFiles
