import FerroLean.Src.ProGPU.FerroUIProGPU.ImageMemory

/-!
  # FerroLean.Src.ProGPU.FerroUIProGPURust.ImageMemory

  Anchored Lean 4 proof module for `src/ProGPU/FerroUI.ProGPU.Rust/image_memory.rs`, `gpu.rs`,
  and `bitmap.rs`, mirroring the VT-S3-FIFO, 2D Shelf Atlas, and Cold-Compressed CPU Backing
  invariants proved in `FerroLean.Src.ProGPU.FerroUIProGPU.ImageMemory`.
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.ImageMemory

open FerroLean.Src.ProGPU.FerroUIProGPU.ImageMemory

/-- Pure-Rust ProGPU VT-S3-FIFO budgets are strictly below GPUI's 64 MiB cap on every platform
    and isolate one-hit scroll scans to 25% of the inactive budget. -/
theorem progpu_rust_vt_s3_fifo_caps_below_gpui (tier : PlatformTier) :
    inactiveTotalCap tier < gpuiCacheCapBytes ∧
    4 * inactiveSmallCap tier = inactiveTotalCap tier :=
  vt_s3_fifo_inactive_caps_strictly_below_gpui tier

/-- Pure-Rust ProGPU forward scroll scan resistance: inactive Small bytes stay bounded by
    `smallCap` without polluting the Main queue. -/
theorem progpu_rust_forward_scan_bounded (smallCap smallBytes itemBytes : Nat) :
    forwardScanStep smallCap smallBytes itemBytes ≤ smallCap :=
  vt_s3_fifo_forward_scan_bounded smallCap smallBytes itemBytes

/-- Pure-Rust ProGPU 2D Shelf Atlas pages satisfy 256-byte row alignment and 1px halo
    disjointness (zero bilinear edge bleed). -/
theorem progpu_rust_shelf_atlas_aligned_and_disjoint (a b : AtlasTile)
    (hsep : a.x + a.w + 2 * atlasHalo ≤ b.x)
    (hb : b.x ≥ atlasHalo) :
    wgpuRowAlign ∣ (atlasSmallPageDim * 4) ∧
    wgpuRowAlign ∣ (atlasLargePageDim * 4) ∧
    a.x + a.w + atlasHalo ≤ b.x - atlasHalo :=
  ⟨shelf_atlas_page_row_alignment_256.1,
   shelf_atlas_page_row_alignment_256.2,
   shelf_atlas_same_shelf_halos_disjoint a b hsep hb⟩

/-- Pure-Rust ProGPU cold CPU backing preserves raw pixel memory while any framebuffer lock is
    active (`pinCount > 0`). -/
theorem progpu_rust_cold_backing_pin_sound (s : CpuBackingState) (qoiAccepted : Bool)
    (hraw : s.backing = .raw) (hpin : s.pinCount > 0) :
    (transitionNoteGpuUploaded s qoiAccepted).backing = .raw ∧
    (transitionDispose s).backing = .raw :=
  cold_backing_pin_preserves_raw s qoiAccepted hraw hpin

end FerroLean.Src.ProGPU.FerroUIProGPURust.ImageMemory
