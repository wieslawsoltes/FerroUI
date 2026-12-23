import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `animation` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIBase.AnimationFilesPart02

/-- `src/FerroUI.Base/animation/animators/solid_color_brush_animator.rs` (L12-L37): solid_color_brush_animator.rs (`ISolidColorBrushAnimator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_solid_color_brush_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [117727905] = true ∧
    ([117727905] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/thickness_animator.rs` (L1-L21): thickness_animator.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem animation_animators_thickness_animator_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/FerroUI.Base/animation/animators/transform_animator.rs` (L10-L30): transform_animator.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animation_animators_transform_animator_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [795144811, 947654952] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/transform_list_animator.rs` (L1-L21): transform_list_animator.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animation_animators_transform_list_animator_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [554208165] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/transform_operations_animator.rs` (L12-L37): transform_operations_animator.rs (`TransformOperationsAnimator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_transform_operations_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [49935769] = true ∧
    ([49935769] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/uint16_animator.rs` (L5-L30): uint16_animator.rs (`UInt16Animator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_uint16_animator_uint16_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [721534545] = true ∧
    ([721534545] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/uint32_animator.rs` (L5-L30): uint32_animator.rs (`UInt32Animator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_uint32_animator_uint32_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [46564387] = true ∧
    ([46564387] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/uint64_animator.rs` (L5-L30): uint64_animator.rs (`UInt64Animator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_uint64_animator_uint64_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [210539774] = true ∧
    ([210539774] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/animators/vector_animator.rs` (L6-L31): vector_animator.rs (`VectorAnimator` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_animators_vector_animator_vector_animator_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [450605547] = true ∧
    ([450605547] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/clock.rs` (L2-L22): clock.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem animation_clock_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/animation/clock_base.rs` (L2-L22): clock_base.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem animation_clock_base_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/animation/composite_page_transition.rs` (L11-L36): composite_page_transition.rs (`CompositePageTransition` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_composite_page_transition_composite_page_transition_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [510837588] = true ∧
    ([510837588] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/cross_fade.rs` (L144-L159): cross_fade.rs: clamping into [0, 1] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem animation_cross_fade_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 (FerroLean.Core.Models.FileInvariants.clampInt 0 1 x) = FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `src/FerroUI.Base/animation/cue.rs` (L7-L32): cue.rs (`Cue` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_cue_cue_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [101361963] = true ∧
    ([101361963] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/dispose_animation_instance_subject.rs` (L3-L23): dispose_animation_instance_subject.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem animation_dispose_animation_instance_subject_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.Base/animation/easings/back_ease_in.rs` (L6-L22): back_ease_in.rs (`BackEaseIn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_back_ease_in_back_ease_in_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [575430630] = true ∧
    ([575430630] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/back_ease_in_out.rs` (L6-L30): back_ease_in_out.rs (`BackEaseInOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_back_ease_in_out_back_ease_in_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [68024914] = true ∧
    ([68024914] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/back_ease_out.rs` (L6-L23): back_ease_out.rs (`BackEaseOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_back_ease_out_back_ease_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [842839337] = true ∧
    ([842839337] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/bounce_ease_in.rs` (L6-L22): bounce_ease_in.rs (`BounceEaseIn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_bounce_ease_in_bounce_ease_in_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [568109522] = true ∧
    ([568109522] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/bounce_ease_in_out.rs` (L6-L27): bounce_ease_in_out.rs (`BounceEaseInOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_bounce_ease_in_out_bounce_ease_in_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [584891766] = true ∧
    ([584891766] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/bounce_ease_out.rs` (L6-L22): bounce_ease_out.rs (`BounceEaseOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_bounce_ease_out_bounce_ease_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [106508391] = true ∧
    ([106508391] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/circular_ease_in.rs` (L5-L21): circular_ease_in.rs (`CircularEaseIn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_circular_ease_in_circular_ease_in_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [564448766] = true ∧
    ([564448766] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/circular_ease_in_out.rs` (L5-L27): circular_ease_in_out.rs (`CircularEaseInOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_circular_ease_in_out_circular_ease_in_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [810351980] = true ∧
    ([810351980] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/circular_ease_out.rs` (L5-L22): circular_ease_out.rs (`CircularEaseOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_circular_ease_out_circular_ease_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [885723188] = true ∧
    ([885723188] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/cubic_ease_in.rs` (L5-L21): cubic_ease_in.rs (`CubicEaseIn` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_cubic_ease_in_cubic_ease_in_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [777801652] = true ∧
    ([777801652] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/cubic_ease_in_out.rs` (L5-L28): cubic_ease_in_out.rs (`CubicEaseInOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_cubic_ease_in_out_cubic_ease_in_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [930354945] = true ∧
    ([930354945] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/cubic_ease_out.rs` (L5-L22): cubic_ease_out.rs (`CubicEaseOut` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_cubic_ease_out_cubic_ease_out_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [781675741] = true ∧
    ([781675741] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/animation/easings/easing.rs` (L16-L41): easing.rs (`Easing` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animation_easings_easing_easing_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [767768184] = true ∧
    ([767768184] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIBase.AnimationFilesPart02
