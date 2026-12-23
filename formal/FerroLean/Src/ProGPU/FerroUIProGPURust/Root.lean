import FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf

/-!
  # FerroLean.Src.ProGPU.FerroUIProGPURust.Root
-/

namespace FerroLean.Src.ProGPU.FerroUIProGPURust.Root

open FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf

-- 26. src/ProGPU/FerroUI.ProGPU.Rust (`bitmap.rs:L112-141`)
theorem progpu_rust_bitmap_row_copy_in_bounds (stride rowBytes height dataLen row : Nat)
    (_hstride : rowBytes ≤ stride)
    (hlen : height > 0 → stride * (height - 1) + rowBytes ≤ dataLen)
    (hrow : row < height) :
    row * stride + rowBytes ≤ dataLen := by
  have hpos : height > 0 := by omega
  have hbound := hlen hpos
  have hrle : row ≤ height - 1 := by omega
  have hmul : row * stride ≤ (height - 1) * stride := Nat.mul_le_mul_right stride hrle
  have hcomm : (height - 1) * stride = stride * (height - 1) := Nat.mul_comm _ _
  omega

/-- Pure-Rust `FerroUI.ProGPU.Rust` (`pipelined_layer.rs` & `device.rs`):
    whole-frame submissions always set `band_preculled = false`, per-band worker submissions
    enable `band_preculled` only when both a band scissor and a per-band stream are active,
    and dirty-row skipping preserves every band overlapping `[dy0, dy1)`. -/
theorem progpu_rust_per_band_preculled_and_dirty_skip_sound
    (hasDamageBand isPerBandStream : Bool) (y0 y1 dy0 dy1 : Int) :
    proGpuBandPreculledEnabled false isPerBandStream = false ∧
    proGpuBandPreculledEnabled hasDamageBand false = false ∧
    (∀ r, y0 ≤ r → r < y1 → dy0 ≤ r → r < dy1 →
      proGpuBandSkippedByDirtyRows y0 y1 dy0 dy1 = false) := by
  refine ⟨by cases isPerBandStream <;> decide,
          by cases hasDamageBand <;> decide,
          (progpu_per_band_dirty_skip_preserves_intersecting_bands y0 y1 dy0 dy1).1⟩

end FerroLean.Src.ProGPU.FerroUIProGPURust.Root
