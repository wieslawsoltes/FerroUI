/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Root
-/

namespace FerroLean.Browser.Root

theorem browser_anchored_edit_utf16_length_conservation
    (oldLen newLen start_ end_ : Int)
    (_h1 : 0 ≤ start_) (_h2 : start_ ≤ end_) (_h3 : end_ ≤ oldLen)
    (h4 : start_ ≤ end_ + (newLen - oldLen)) :
    let newEnd := end_ + (newLen - oldLen)
    start_ ≤ newEnd ∧ oldLen - (end_ - start_) + (newEnd - start_) = newLen := by
  dsimp only
  omega

end FerroLean.Browser.Root
