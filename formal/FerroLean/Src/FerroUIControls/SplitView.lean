/-!
  # FerroLean.Src.FerroUIControls.SplitView
-/

namespace FerroLean.Src.FerroUIControls.SplitView

inductive SplitMode | inline | compactInline | overlay | compactOverlay deriving DecidableEq, Repr

def isOverlayMode : SplitMode → Bool | .overlay | .compactOverlay => true | _ => false
def closedPaneLen (m : SplitMode) (compactLen : Nat) : Nat :=
  match m with | .compactInline | .compactOverlay => compactLen | _ => 0

theorem split_view_display_modes_overlay_vs_compact_exact (compactLen : Nat) :
    isOverlayMode .overlay = true ∧ isOverlayMode .inline = false ∧
    closedPaneLen .compactOverlay compactLen = compactLen ∧
    closedPaneLen .overlay compactLen = 0 := by
  simp [isOverlayMode, closedPaneLen]

end FerroLean.Src.FerroUIControls.SplitView
