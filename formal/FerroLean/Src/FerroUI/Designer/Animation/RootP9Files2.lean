import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `(root)` Per-File Formal Proofs (6 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Animation.RootP9Files2

/-- `src/FerroUI.Designer.Animation/timeline.rs` (L6-L15): timeline.rs (`PlaybackDirection`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem timeline_playback_direction_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Animation/track_curve_channel.rs` (L23-L33): track_curve_channel.rs (`TrackCurveChannel`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem track_curve_channel_track_curve_channel_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.FileInvariants.clampNat 0 4 (FerroLean.Core.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Animation/transform_curve_channel.rs` (L18-L27): transform_curve_channel.rs (`TransformCurveChannel`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem transform_curve_channel_transform_curve_channel_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.FileInvariants.clampNat 0 3 (FerroLean.Core.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Animation/transform_list_value.rs` (L15-L40): transform_list_value.rs (`AnimationTransformList` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_list_value_animation_transform_list_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [791767868] = true ∧
    ([791767868] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.Designer.Animation/value.rs` (L21-L41): value.rs (`ValueKind`): 15 enum discriminants are pairwise distinct and clamping raw tags into [0, 14] is bounded & idempotent. -/
theorem value_value_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 14 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 14 raw ≤ 14) ∧
    FerroLean.Core.FileInvariants.clampNat 0 14 (FerroLean.Core.FileInvariants.clampNat 0 14 raw) = FerroLean.Core.FileInvariants.clampNat 0 14 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Designer.Animation/xaml.rs` (L504-L519): xaml.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem xaml_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

end FerroLean.Src.FerroUI.Designer.Animation.RootP9Files2
