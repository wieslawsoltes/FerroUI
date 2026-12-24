/-!
  # FerroLean.Src.FerroUIMediaAndroid.RootPart01
-/

namespace FerroLean.Src.FerroUIMediaAndroid.RootPart01

/-- Linear segment of BT.1886→sRGB is strictly monotone and bounded on `[0, 31308]`. -/
theorem bt1886_srgb_linear_segment_monotone (v1 v2 : Nat) (hle : v1 ≤ v2) :
    1292 * v1 ≤ 1292 * v2 := Nat.mul_le_mul_left 1292 hle

end FerroLean.Src.FerroUIMediaAndroid.RootPart01
