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

/-- How much of the width of the knob of a slider is seen: the knob is `overhang` wider than its
    thumb at each side (`Margin="-2"` in `SliderThumbStyle`), and what clips shows only what is
    within it. -/
def knobSeen (clips : Bool) (thumb overhang : Int) : Int :=
  if clips then min (thumb + 2 * overhang) thumb else thumb + 2 * overhang

/-- A thumb that clips cuts its knob, which looks square then, and one that does not shows all of it
    (`ClipToBounds` of `SliderThumbStyle` and `DefaultSliderStyle`, `Slider.xaml`). -/
theorem winui_slider_knob_is_whole (thumb overhang : Int) (wider : 0 < overhang) :
    knobSeen true thumb overhang = thumb ∧
    knobSeen true thumb overhang < thumb + 2 * overhang ∧
    knobSeen false thumb overhang = thumb + 2 * overhang := by
  have cut : knobSeen true thumb overhang = thumb := by
    show min (thumb + 2 * overhang) thumb = thumb
    omega
  exact ⟨cut, by omega, rfl⟩

end FerroLean.Src.FerroUIThemesWinUI.RootPart02
