/-!
  # FerroLean.Src.FerroUIMediaLinux.Native
-/

namespace FerroLean.Src.FerroUIMediaLinux.Native

def planeExtent (rows stride rowBytes : Nat) : Nat :=
  (rows - 1) * stride + rowBytes

def nv12ChromaRowBytes (w : Nat) : Nat :=
  ((w + 1) / 2) * 2

theorem linux_dmabuf_plane_extent_and_nv12_chroma_bounds (rows stride rowBytes w : Nat)
    (hrows : 0 < rows) (hs : rowBytes ≤ stride) :
    rows * rowBytes ≤ planeExtent rows stride rowBytes ∧
    planeExtent rows stride rowBytes ≤ rows * stride ∧
    nv12ChromaRowBytes w % 2 = 0 ∧
    w ≤ nv12ChromaRowBytes w ∧ nv12ChromaRowBytes w ≤ w + 1 := by
  unfold planeExtent nv12ChromaRowBytes
  cases rows with
  | zero => omega
  | succ r =>
    simp only [Nat.add_sub_cancel, Nat.succ_mul]
    have hmul : r * rowBytes ≤ r * stride := Nat.mul_le_mul_left r hs
    refine ⟨by omega, by omega, by omega, by omega, by omega⟩

end FerroLean.Src.FerroUIMediaLinux.Native
