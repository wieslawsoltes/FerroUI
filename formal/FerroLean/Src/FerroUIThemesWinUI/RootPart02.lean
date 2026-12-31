/-!
  # FerroLean.Src.FerroUIThemesWinUI.RootPart02
-/

namespace FerroLean.Src.FerroUIThemesWinUI.RootPart02

def updateHc (oldFollows newFollows : Bool) (users : Nat) : Bool × Nat :=
  if oldFollows = newFollows then (false, users)
  else if newFollows then (decide (users = 0), users + 1)
  else (decide (users = 1), users - 1)

theorem winui_high_contrast_refcount_edges_and_idempotent (f : Bool) (u : Nat) :
    updateHc f f u = (false, u) ∧
    updateHc false true 0 = (true, 1) ∧
    updateHc true false 1 = (true, 0) ∧
    (updateHc false true (u + 1)).1 = false := by
  cases f <;> simp [updateHc]

/-- Models `ScrollViewer.xaml` `PART_ContentPresenter` column/row span (`compiled_xaml.rs`):
    overlay scrollbars (`allowAutoHide = true`) let content span 2 tracks; non-auto-hide
    (`allowAutoHide = false`) restricts content to track 0 (span 1), disjoint from track 1. -/
def scrollContentSpan (allowAutoHide : Bool) : Nat :=
  if allowAutoHide then 2 else 1

/-- **WinUI ScrollViewer Non-AutoHide Span Separation Law (`ScrollViewer.xaml`, `compiled_xaml.rs`)**:
    When `AllowAutoHide = false`, `PART_ContentPresenter` occupies only track `[0, 1)`, keeping
    it strictly disjoint from the scrollbar track at index `1` (`0 + span ≤ 1`), while
    `AllowAutoHide = true` retains the overlay span of `2`. -/
theorem winui_scroll_viewer_non_autohide_span_separation_sound :
    scrollContentSpan false = 1 ∧
    0 + scrollContentSpan false ≤ 1 ∧
    scrollContentSpan true = 2 := by
  unfold scrollContentSpan
  exact ⟨rfl, by decide, rfl⟩

end FerroLean.Src.FerroUIThemesWinUI.RootPart02
