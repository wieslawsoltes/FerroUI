/-!
  # FerroLean.Src.FerroUILiveCharts.Measure
-/

namespace FerroLean.Src.FerroUILiveCharts.Measure

structure LcBounds where
  lo : Int
  hi : Int
  deriving DecidableEq

def appendBounds (a b : LcBounds) : LcBounds :=
  ⟨min a.lo b.lo, max a.hi b.hi⟩

theorem bounds_append_semilattice_and_nonneg_delta (a b c : LcBounds)
    (ha : a.lo ≤ a.hi) (hb : b.lo ≤ b.hi) :
    appendBounds a b = appendBounds b a ∧
    appendBounds (appendBounds a b) c = appendBounds a (appendBounds b c) ∧
    appendBounds a a = a ∧
    (appendBounds a b).lo ≤ (appendBounds a b).hi := by
  rcases a with ⟨al, ah⟩; rcases b with ⟨bl, bh⟩; rcases c with ⟨cl, ch⟩
  dsimp only at ha hb
  simp only [appendBounds, LcBounds.mk.injEq]
  refine ⟨⟨by omega, by omega⟩, ⟨by omega, by omega⟩, ⟨by omega, by omega⟩, by omega⟩

end FerroLean.Src.FerroUILiveCharts.Measure
