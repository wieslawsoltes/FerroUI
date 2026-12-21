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

end FerroLean.Src.FerroUIMediaBrowser.Root
