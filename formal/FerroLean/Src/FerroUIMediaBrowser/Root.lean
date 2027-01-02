/-!
  # FerroLean.Src.FerroUIMediaBrowser.Root
-/

namespace FerroLean.Src.FerroUIMediaBrowser.Root

-- 3. src/FerroUI.Media.Browser (`lib.rs:L250-296`)
def browserFrameBytes (w h : Nat) (transfer analysis : Bool) : Nat :=
  w * h * 4 * (if transfer && analysis then 2 else 1)

theorem media_browser_frame_budget_encloses_plane (w h budget : Nat) (tr an : Bool)
    (hfit : browserFrameBytes w h tr an ≤ budget) :
    4 * w * h ≤ browserFrameBytes w h tr an ∧ browserFrameBytes w h tr an ≤ budget := by
  unfold browserFrameBytes at *
  have hcomm : 4 * w * h = w * h * 4 := by
    rw [Nat.mul_comm 4 w, Nat.mul_assoc, Nat.mul_comm 4 h, ← Nat.mul_assoc]
  cases tr <;> cases an <;> simp at * <;> omega

/-! ## A video with an alpha channel

  `lib.rs` (`BrowserFrameStream::poll`): the first picture of a source says whether the source has an
  alpha channel, and its frames are premultiplied or opaque from then on.
-/

/-- What a stream knows of its source after one more picture, which says `says` when it is asked. -/
def learned (known : Option Bool) (says : Bool) : Option Bool := some (known.getD says)

/-- The alpha of a stream is what its first picture said, however many follow: no frame of a video
    changes between opaque and see-through. -/
theorem media_browser_stream_alpha_is_constant (first : Bool) (later : List Bool) :
    later.foldl learned (learned none first) = some first := by
  have keeps : ∀ (rest : List Bool), rest.foldl learned (some first) = some first := by
    intro rest
    induction rest with
    | nil => rfl
    | cons _ _ ih => simpa [learned] using ih
  simpa [learned] using keeps later

end FerroLean.Src.FerroUIMediaBrowser.Root
