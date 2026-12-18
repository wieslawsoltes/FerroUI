/-!
  # FerroLean.Src.FerroUILiveCharts.RootPart02
-/

namespace FerroLean.Src.FerroUILiveCharts.RootPart02

structure LcRect where
  x : Int
  y : Int
  w : Int
  h : Int
  deriving DecidableEq

def moveRect (r : LcRect) (dx dy : Int) : LcRect :=
  ⟨r.x + dx, r.y + dy, r.w, r.h⟩

theorem livecharts_move_rect_group_action_and_size_invariant (r : LcRect) (dx1 dy1 dx2 dy2 : Int) :
    moveRect r 0 0 = r ∧
    moveRect (moveRect r dx1 dy1) dx2 dy2 = moveRect r (dx1 + dx2) (dy1 + dy2) ∧
    moveRect (moveRect r dx1 dy1) (-dx1) (-dy1) = r ∧
    (moveRect r dx1 dy1).w = r.w ∧ (moveRect r dx1 dy1).h = r.h := by
  rcases r with ⟨rx, ry, rw, rh⟩
  refine ⟨?_, ?_, ?_, rfl, rfl⟩
  · simp [moveRect]
  · simp only [moveRect, LcRect.mk.injEq]; exact ⟨by omega, by omega, trivial, trivial⟩
  · simp only [moveRect, LcRect.mk.injEq]; exact ⟨by omega, by omega, trivial, trivial⟩

end FerroLean.Src.FerroUILiveCharts.RootPart02
