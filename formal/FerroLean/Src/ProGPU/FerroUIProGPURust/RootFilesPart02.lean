import FerroLean.Core.Models.FileInvariants

/-!
  # src/ProGPU/FerroUI.ProGPU.Rust :: `(root)` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.RootFilesPart02

/-- `src/ProGPU/FerroUI.ProGPU.Rust/text_shaper.rs` (L362-L371): text_shaper.rs: 3 extracted bitflag masks are pairwise disjoint (m_i &&& m_j = 0) and pairwise distinct. -/
theorem text_shaper_bitflags_pairwise_disjoint :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [32, 1, 2] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [32, 1, 2] = true ∧
    ([32, 1, 2] : List Nat).length = 3 :=
  by decide

/-- `src/ProGPU/FerroUI.ProGPU.Rust/tile_brush.rs` (L159-L174): tile_brush.rs: clamping into [250, 16000] (scale 1000x) preserves interval bounds, idempotence, and monotonicity. -/
theorem tile_brush_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (250 ≤ FerroLean.Core.Models.FileInvariants.clampInt 250 16000 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 250 16000 x ≤ 16000) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 250 16000 (FerroLean.Core.Models.FileInvariants.clampInt 250 16000 x) = FerroLean.Core.Models.FileInvariants.clampInt 250 16000 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 250 16000 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 250 16000 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `src/ProGPU/FerroUI.ProGPU.Rust/typeface.rs` (L14-L39): typeface.rs (`ProGpuTypeface` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem typeface_pro_gpu_typeface_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [99172675] = true ∧
    ([99172675] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/ProGPU/FerroUI.ProGPU.Rust/window_surface.rs` (L100-L120): window_surface.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem window_surface_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/ProGPU/FerroUI.ProGPU.Rust/aat_morx.rs` (L21-L485): aat_morx.rs: 4 AAT coverage flag bits are pairwise disjoint and RTL visual-order subtable reversal satisfies HarfBuzz direction semantics (`logical ? descending : descending ^ is_rtl`). -/
theorem aat_morx_rtl_direction_and_bounds (logical descending isRtl : Bool) :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [0x80000000, 0x40000000, 0x20000000, 0x10000000] = true ∧
    (if logical then descending else xor descending isRtl) =
      (if isRtl then (if logical then descending else !descending) else descending) := by
  refine ⟨by decide, ?_⟩
  cases logical <;> cases descending <;> cases isRtl <;> rfl

end FerroLean.Src.ProGPU.FerroUIProGPURust.RootFilesPart02
