/-!
  # FerroLean.Src.Pretext.FerroUIPretextMedia.Root
-/

namespace FerroLean.Src.Pretext.FerroUIPretextMedia.Root

-- 16. src/Pretext/FerroUI.Pretext.Media (`ferro_text_measurer_factory.rs:L284-304`)
def bidiLevelIsLtr (level : Nat) : Bool := level % 2 == 0

theorem pretext_media_bidi_parity_partition (level : Nat) :
    (bidiLevelIsLtr level = true ↔ level % 2 = 0) ∧
    (bidiLevelIsLtr (level + 1) = !bidiLevelIsLtr level) := by
  unfold bidiLevelIsLtr
  constructor
  · simp
  · by_cases h : level % 2 = 0
    · have h1 : (level + 1) % 2 = 1 := by omega
      simp [h, h1]
    · have h0 : level % 2 = 1 := by omega
      have h1 : (level + 1) % 2 = 0 := by omega
      simp [h0, h1]

end FerroLean.Src.Pretext.FerroUIPretextMedia.Root
