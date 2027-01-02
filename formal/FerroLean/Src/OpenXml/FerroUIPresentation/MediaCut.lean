/-!
  # FerroUI.Presentation: how loud a sound or a video is that is cut and fades

  The model of `MediaCut` in `model/shape.rs`, in milliseconds and with volumes in thousandths. The
  show, the editor and the sound of an exported video use it.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.MediaCut

/-- What is cut off a file, and how long it fades. -/
structure Cut where
  start : Nat
  stop : Nat
  fadeIn : Nat
  fadeOut : Nat

/-- Where the file ends, never before its start. -/
def Cut.finish (cut : Cut) (duration : Nat) : Nat := max (duration - cut.stop) cut.start

/-- How far a fade is, in thousandths. -/
def part (since fade : Nat) : Nat := if 0 < fade then min (since * 1000 / fade) 1000 else 1000

/-- `MediaCut::volume_at`, times the volume that is set for the file. -/
def Cut.volumeAt (cut : Cut) (volume time duration : Nat) : Nat :=
  min volume 1000 * part (time - cut.start) cut.fadeIn / 1000 *
    part (cut.finish duration - time) cut.fadeOut / 1000

theorem part_le (since fade : Nat) : part since fade ≤ 1000 := by
  simp only [part]; split <;> omega

/-- `model/shape.rs`: fades only make a file less loud. -/
theorem media_cut_fades_are_not_louder (cut : Cut) (volume time duration : Nat) :
    cut.volumeAt volume time duration ≤ min volume 1000 := by
  simp only [Cut.volumeAt]
  have h_in := part_le (time - cut.start) cut.fadeIn
  have h_out := part_le (cut.finish duration - time) cut.fadeOut
  refine Nat.div_le_of_le_mul ?_
  have h_first : min volume 1000 * part (time - cut.start) cut.fadeIn / 1000 ≤ min volume 1000 :=
    Nat.div_le_of_le_mul (by rw [Nat.mul_comm 1000]; exact Nat.mul_le_mul_left _ h_in)
  rw [Nat.mul_comm 1000]
  exact Nat.mul_le_mul h_first h_out

/-- `model/shape.rs`: what fades is silent where it starts and where it ends, and as loud as it is
    set in between. -/
theorem media_cut_fades_from_and_to_silence (cut : Cut) (volume time duration : Nat)
    (h_in : 0 < cut.fadeIn) (h_out : 0 < cut.fadeOut) (h_volume : volume ≤ 1000) :
    cut.volumeAt volume cut.start duration = 0 ∧
    cut.volumeAt volume (cut.finish duration) duration = 0 ∧
    (cut.start + cut.fadeIn ≤ time → time + cut.fadeOut ≤ cut.finish duration →
      cut.volumeAt volume time duration = volume) := by
  refine ⟨by simp [Cut.volumeAt, part, h_in], by simp [Cut.volumeAt, part, h_out], ?_⟩
  intro h_after h_before
  have full : ∀ since fade, 0 < fade → fade ≤ since → part since fade = 1000 := by
    intro since fade h h_le
    have : 1000 ≤ since * 1000 / fade := by
      rw [Nat.le_div_iff_mul_le h, Nat.mul_comm]
      exact Nat.mul_le_mul_right _ h_le
    simp only [part, h, ↓reduceIte]
    omega
  simp only [Cut.volumeAt]
  rw [full _ _ h_in (by omega), full _ _ h_out (by omega)]
  omega

end FerroLean.Src.OpenXml.FerroUIPresentation.MediaCut
