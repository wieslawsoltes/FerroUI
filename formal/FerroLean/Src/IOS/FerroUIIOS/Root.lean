/-!
  # FerroLean.Src.IOS.FerroUIIOS.Root
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Root

/-- `iOS` `screen_bounds` orientation swap is an exact involution preserving area `w * h`. -/
def iosNormalizeBounds (scaledW scaledH nativeW nativeH : Nat) : Nat × Nat :=
  if scaledW > scaledH ∧ nativeW < nativeH then (nativeH, nativeW) else (nativeW, nativeH)

theorem ios_screen_bounds_preserves_area (sw sh nw nh : Nat) :
    let (w', h') := iosNormalizeBounds sw sh nw nh
    w' * h' = nw * nh := by
  unfold iosNormalizeBounds
  dsimp only
  split
  · exact Nat.mul_comm nh nw
  · rfl

end FerroLean.Src.IOS.FerroUIIOS.Root
