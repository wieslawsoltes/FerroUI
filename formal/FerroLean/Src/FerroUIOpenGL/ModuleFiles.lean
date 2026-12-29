import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIOpenGL.ModuleFiles

/-- `src/FerroUI.OpenGL/features/i_gl_skia_specific_options_feature.rs`: i_gl_skia_specific_options_feature.rs: slice containment invariant for exported module contracts. -/
theorem features_i_gl_skia_specific_options_feature_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.OpenGL/features/i_web_gl_canvas_feature.rs`: i_web_gl_canvas_feature.rs: slice containment invariant for exported module contracts. -/
theorem features_i_web_gl_canvas_feature_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIOpenGL.ModuleFiles
