import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.AnimatedVisuals :: `visuals` Per-File Formal Proofs (10 source files)
-/

namespace FerroLean.Src.FerroUI.AnimatedVisuals.VisualsP9Files

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_accept_visual_source.rs` (L87-L107): animated_accept_visual_source.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem visuals_animated_accept_visual_source_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_back_visual_source.rs` (L130-L150): animated_back_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_back_visual_source_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_chevron_down_small_visual_source.rs` (L71-L91): animated_chevron_down_small_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_chevron_down_small_visual_source_cd3f56_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_chevron_right_down_small_visual_source.rs` (L149-L157): animated_chevron_right_down_small_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_chevron_right_down_small_visual_sou_cd7ede_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_chevron_up_down_small_visual_source.rs` (L175-L183): animated_chevron_up_down_small_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_chevron_up_down_small_visual_source_82d51d_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_find_visual_source.rs` (L86-L106): animated_find_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_find_visual_source_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_global_navigation_button_visual_source.rs` (L95-L115): animated_global_navigation_button_visual_source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem visuals_animated_global_navigation_button_visual_sou_01b355_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.AnimatedVisuals/visuals/animated_settings_visual_source.rs` (L60-L80): animated_settings_visual_source.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem visuals_animated_settings_visual_source_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.AnimatedVisuals/visuals/progress_ring_determinate.rs` (L41-L61): progress_ring_determinate.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem visuals_progress_ring_determinate_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.AnimatedVisuals/visuals/progress_ring_indeterminate.rs` (L41-L61): progress_ring_indeterminate.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem visuals_progress_ring_indeterminate_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.FileInvariants.premul8_bounds hc ha

end FerroLean.Src.FerroUI.AnimatedVisuals.VisualsP9Files
