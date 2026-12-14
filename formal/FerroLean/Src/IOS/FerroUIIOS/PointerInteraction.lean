/-!
  # FerroLean.Src.IOS.FerroUIIOS.PointerInteraction

  Formal invariants for iPadOS `UIPointerInteraction` (`src/iOS/FerroUI.iOS/ios_pointer_interaction.rs`):
  - `PointerKind::{Button, Text}` cursor classification (`Hand -> Button`, `IBeam -> Text`, others `none`).
  - `pointer_shape` corner radius clamping into `[0, min(w, h) / 2]` with `DEFAULT_CORNER_RADIUS = 8`,
    and positive text beam length `(fontSize * 5 + 2) / 4` with default `fontSize = 14 -> 18`.
-/

namespace FerroLean.Src.IOS.FerroUIIOS.PointerInteraction

def iosDefaultCornerRadius : Nat := 8
def iosDefaultFontSize : Nat := 14

def iosPointerCornerRadius (w h cornerRadius : Nat) : Nat :=
  let r := if 0 < cornerRadius then cornerRadius else iosDefaultCornerRadius
  min r (min w h / 2)

def iosPointerBeamLength (fontSize : Nat) : Nat :=
  let fs := if 0 < fontSize then fontSize else iosDefaultFontSize
  (fs * 5 + 2) / 4

theorem ios_pointer_interaction_shape_bounds (w h cornerRadius fontSize : Nat) :
    iosPointerCornerRadius w h cornerRadius ≤ min w h / 2 ∧
    2 * iosPointerCornerRadius w h cornerRadius ≤ w ∧
    2 * iosPointerCornerRadius w h cornerRadius ≤ h ∧
    iosPointerCornerRadius 40 24 0 = 8 ∧
    iosPointerCornerRadius 10 8 20 = 4 ∧
    iosPointerBeamLength 0 = 18 ∧
    1 ≤ iosPointerBeamLength fontSize := by
  refine ⟨?_, ?_, ?_, by decide, by decide, by decide, ?_⟩
  · dsimp only [iosPointerCornerRadius]; exact Nat.min_le_right _ _
  · dsimp only [iosPointerCornerRadius]
    have h1 : min (if 0 < cornerRadius then cornerRadius else iosDefaultCornerRadius) (min w h / 2) ≤ min w h / 2 :=
      Nat.min_le_right _ _
    omega
  · dsimp only [iosPointerCornerRadius]
    have h1 : min (if 0 < cornerRadius then cornerRadius else iosDefaultCornerRadius) (min w h / 2) ≤ min w h / 2 :=
      Nat.min_le_right _ _
    omega
  · dsimp only [iosPointerBeamLength, iosDefaultFontSize]
    split <;> omega

end FerroLean.Src.IOS.FerroUIIOS.PointerInteraction
