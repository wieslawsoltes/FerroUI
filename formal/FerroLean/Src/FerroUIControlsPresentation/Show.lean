/-!
  # FerroUI.Controls.Presentation: sounds and videos of a show, and printed slides

  The model of `ShowMediaFile` in `show/media.rs`, in milliseconds and with volumes in thousandths,
  and of `grid_of` in `print.rs`.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.Show

/-- What is cut off a file, and how long it fades. -/
structure Cut where
  start : Nat
  stop : Nat
  fadeIn : Nat
  fadeOut : Nat

/-- `ShowMediaFile::end`. -/
def Cut.finish (cut : Cut) (duration : Nat) : Nat := max (duration - cut.stop) cut.start

/-- How far a fade is, in thousandths. -/
def part (since fade : Nat) : Nat := if 0 < fade then min (since * 1000 / fade) 1000 else 1000

/-- `ShowMediaFile::volume_at`. -/
def Cut.volumeAt (cut : Cut) (volume time duration : Nat) : Nat :=
  min volume 1000 * part (time - cut.start) cut.fadeIn / 1000 *
    part (cut.finish duration - time) cut.fadeOut / 1000

/-- `show/media.rs`: a file never ends before it starts, and not after its own end when it starts
    inside of it. -/
theorem show_media_ends_after_its_start (cut : Cut) (duration : Nat) :
    cut.start ≤ cut.finish duration ∧ (cut.start ≤ duration → cut.finish duration ≤ duration) := by
  simp only [Cut.finish]
  omega

theorem part_le (since fade : Nat) : part since fade ≤ 1000 := by
  simp only [part]; split <;> omega

/-- `show/media.rs`: fades only make a file less loud. -/
theorem show_media_fades_are_not_louder (cut : Cut) (volume time duration : Nat) :
    cut.volumeAt volume time duration ≤ min volume 1000 := by
  simp only [Cut.volumeAt]
  have h_in := part_le (time - cut.start) cut.fadeIn
  have h_out := part_le (cut.finish duration - time) cut.fadeOut
  refine Nat.div_le_of_le_mul ?_
  have h_first : min volume 1000 * part (time - cut.start) cut.fadeIn / 1000 ≤ min volume 1000 :=
    Nat.div_le_of_le_mul (by rw [Nat.mul_comm 1000]; exact Nat.mul_le_mul_left _ h_in)
  rw [Nat.mul_comm 1000]
  exact Nat.mul_le_mul h_first h_out

/-- `show/media.rs`: what fades is silent where it starts and where it ends, and as loud as it is
    set in between. -/
theorem show_media_fades_from_and_to_silence (cut : Cut) (volume time duration : Nat)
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

/-- `grid_of`: the columns and the rows of the slides on a page. -/
def gridOf (count : Nat) (isWide : Bool) : Nat × Nat :=
  let (short, long) := match count with
    | 0 | 1 => (1, 1)
    | 2 => (1, 2)
    | 3 => (1, 3)
    | 4 => (2, 2)
    | 5 | 6 => (2, 3)
    | _ => (3, 3)
  if isWide && count != 3 then (long, short) else (short, long)

/-- `print.rs`: a page has a place for each of its slides, up to nine. -/
theorem print_page_has_a_place_for_each_slide :
    ∀ count ∈ List.range 10, ∀ isWide : Bool, count ≤ (gridOf count isWide).1 * (gridOf count isWide).2 := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.Show
