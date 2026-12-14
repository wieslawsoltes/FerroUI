/-!
  # FerroLean.Src.FerroUIMediaAndroid.RootPart02
-/

namespace FerroLean.Src.FerroUIMediaAndroid.RootPart02

def swapDims (swaps : Bool) (w h : Nat) : Nat × Nat :=
  if swaps then (h, w) else (w, h)

theorem android_rgba_axis_swap_involution_and_bytes (swaps : Bool) (w h : Nat) :
    let d := swapDims swaps w h
    swapDims swaps d.1 d.2 = (w, h) ∧
    d.1 * d.2 * 4 = w * h * 4 ∧
    (d.1 * 4) * d.2 = w * h * 4 := by
  cases swaps <;> simp [swapDims, Nat.mul_comm, Nat.mul_assoc, Nat.mul_left_comm]

end FerroLean.Src.FerroUIMediaAndroid.RootPart02
