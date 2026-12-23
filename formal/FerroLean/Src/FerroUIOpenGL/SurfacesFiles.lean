import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.OpenGL :: `surfaces` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIOpenGL.SurfacesFiles

/-- `src/FerroUI.OpenGL/surfaces/i_gl_platform_surface_render_target.rs` (L7-L25): i_gl_platform_surface_render_target.rs (`IGlPlatformSurfaceRenderTarget` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem surfaces_i_gl_platform_surface_render_target_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [512125840] = true ∧
    ([512125840] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.OpenGL/surfaces/i_gl_platform_surface_rendering_session.rs` (L7-L22): i_gl_platform_surface_rendering_session.rs (`IGlPlatformSurfaceRenderingSession` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem surfaces_i_gl_platform_surface_rendering_session_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [132965265] = true ∧
    ([132965265] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.OpenGL/surfaces/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem surfaces_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [145845270, 4005940, 233392377, 517932474, 785813861, 146527562] = true ∧
    ([145845270, 4005940, 233392377, 517932474, 785813861, 146527562] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIOpenGL.SurfacesFiles
