/-!
  # FerroLean.Src.FerroUIMediaApple.Native
-/

namespace FerroLean.Src.FerroUIMediaApple.Native

inductive ColorPrimaries | bt709 | other deriving DecidableEq
inductive ColorTransfer | srgb | rec709 | other deriving DecidableEq

def classifyColor (p : ColorPrimaries) (t : ColorTransfer) : Nat :=
  match p, t with
  | .bt709, .srgb => 1
  | .bt709, .rec709 => 2
  | _, _ => 0

theorem apple_cvpixelbuffer_color_classification_conservative (p : ColorPrimaries) (t : ColorTransfer) :
    classifyColor p t ≤ 2 ∧
    (p ≠ .bt709 → classifyColor p t = 0) ∧
    (t = .other → classifyColor p t = 0) ∧
    classifyColor .bt709 .srgb = 1 ∧
    classifyColor .bt709 .rec709 = 2 := by
  cases p <;> cases t <;> simp [classifyColor]

end FerroLean.Src.FerroUIMediaApple.Native
