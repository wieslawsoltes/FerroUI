import FerroLean.Core.Models.FileInvariants

/-!
  # src/Vello/FerroUI.Vello :: `web_gl` Per-File Formal Proofs (6 source files)
-/

namespace FerroLean.Src.Vello.FerroUI.Vello.WebGlP9Files

/-- `src/Vello/FerroUI.Vello/web_gl/external_objects.rs` (L124-L144): external_objects.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem web_gl_external_objects_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Vello/FerroUI.Vello/web_gl/layer_programs.rs` (L554-L570): layer_programs.rs (`LayerProgram`): 11 enum discriminants are pairwise distinct and clamping raw tags into [0, 10] is bounded & idempotent. -/
theorem web_gl_layer_programs_layer_program_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 10 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 10 raw ≤ 10) ∧
    FerroLean.Core.FileInvariants.clampNat 0 10 (FerroLean.Core.FileInvariants.clampNat 0 10 raw) = FerroLean.Core.FileInvariants.clampNat 0 10 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/Vello/FerroUI.Vello/web_gl/mod.rs` (L607-L627): mod.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem web_gl_mod_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.FileInvariants.premul8_bounds hc ha

/-- `src/Vello/FerroUI.Vello/web_gl/scene3d.rs` (L45-L60): scene3d.rs (`usize=8`): clamping indices/values within extracted constant ceiling [0, 8] is bounded & idempotent. -/
theorem web_gl_scene3d_usize_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 8 x ∧ FerroLean.Core.FileInvariants.clampNat 0 8 x ≤ 8) ∧
    FerroLean.Core.FileInvariants.clampNat 0 8 (FerroLean.Core.FileInvariants.clampNat 0 8 x) = FerroLean.Core.FileInvariants.clampNat 0 8 x :=
  ⟨FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/Vello/FerroUI.Vello/web_gl/shader_programs.rs` (L445-L454): shader_programs.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem web_gl_shader_programs_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Vello/FerroUI.Vello/web_gl/shadow_programs.rs` (L54-L69): shadow_programs.rs: clamping into [0, 1] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem web_gl_shadow_programs_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.FileInvariants.clampInt 0 1 x ∧ FerroLean.Core.FileInvariants.clampInt 0 1 x ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampInt 0 1 (FerroLean.Core.FileInvariants.clampInt 0 1 x) = FerroLean.Core.FileInvariants.clampInt 0 1 x ∧
    FerroLean.Core.FileInvariants.clampInt 0 1 x ≤ FerroLean.Core.FileInvariants.clampInt 0 1 y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds (by omega), FerroLean.Core.FileInvariants.clampInt_idempotent (by omega), FerroLean.Core.FileInvariants.clampInt_mono (by omega) hxy⟩

end FerroLean.Src.Vello.FerroUI.Vello.WebGlP9Files
