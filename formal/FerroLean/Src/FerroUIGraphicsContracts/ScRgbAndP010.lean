/-!
  # FerroLean.Src.FerroUIGraphicsContracts.ScRgbAndP010

  Paper-white luminance clamping (`color.rs`) and HDR10 4:2:0 P010 plane stride geometry (`metadata.rs`).
-/

namespace FerroLean.Src.FerroUIGraphicsContracts.ScRgbAndP010

/-- Clamps UI paper-white luminance in nits to the hardware range `[80, 1000]`. -/
def clampPaperWhiteNits (nits : Nat) : Nat :=
  max 80 (min nits 1000)

/-- Minimum luma row stride (`width * 2`) and interleaved UV row stride (`((width + 1) / 2) * 4`)
    for 10-bit-in-16-bit semi-planar 4:2:0 HDR10 (`FrameFormat::P010`). -/
def p010LumaStride (width : Nat) : Nat := width * 2
def p010ChromaStride (width : Nat) : Nat := ((width + 1) / 2) * 4

/-- **scRGB Paper-White & P010 HDR10 Plane Geometry Law (`color.rs`, `metadata.rs`)**:
    Paper-white clamping always stays within `[80, 1000]` nits, and every valid P010 frame width
    (`width ≥ 2`) has strictly positive, 2-byte aligned luma stride and 4-byte aligned chroma stride
    at least as wide as `width * 2`. -/
theorem scrgb_paper_white_clamp_and_p010_plane_bounds (nits width : Nat) (hw : 2 ≤ width) :
    80 ≤ clampPaperWhiteNits nits ∧ clampPaperWhiteNits nits ≤ 1000 ∧
    0 < p010LumaStride width ∧ p010LumaStride width % 2 = 0 ∧
    p010LumaStride width ≤ p010ChromaStride width ∧ p010ChromaStride width % 4 = 0 := by
  unfold clampPaperWhiteNits p010LumaStride p010ChromaStride
  omega

end FerroLean.Src.FerroUIGraphicsContracts.ScRgbAndP010
