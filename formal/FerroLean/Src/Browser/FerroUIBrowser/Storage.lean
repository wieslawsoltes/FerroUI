/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Storage
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Storage

def blobRead (pos len buf : Nat) : Nat × Nat :=
  let start := min pos len
  let cnt := min buf (len - start)
  (start, cnt)

def blobSeekOk (target : Int) : Bool := decide (0 ≤ target)

theorem browser_blob_stream_read_bounds_and_nonneg_seek (pos len buf : Nat) (target : Int) :
    let (s, c) := blobRead pos len buf
    s + c ≤ len ∧ c ≤ buf ∧ (target < 0 → blobSeekOk target = false) := by
  dsimp only [blobRead, blobSeekOk]
  refine ⟨by omega, by omega, ?_⟩
  intro h; simp [Int.not_le.mpr h]

end FerroLean.Src.Browser.FerroUIBrowser.Storage
