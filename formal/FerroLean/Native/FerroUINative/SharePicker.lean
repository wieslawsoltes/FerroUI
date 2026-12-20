/-!
  # native/FerroUI.Native :: `FrnSharePicker` ObjC++ Bridge (`OSX/FrnSharePicker.h`, `.mm`, #1848)
-/

namespace FerroLean.Native.FerroUINative.SharePicker

/-- `FrnSharePicker::showAt:hasAnchor:events:` succeeds only when the view has a window and
    at least one item was staged into `_items`. -/
def canShowSharePicker (hasWindow : Bool) (itemCount : Nat) : Bool :=
  hasWindow && (itemCount > 0)

theorem frn_share_picker_fail_closed_empty_or_detached (hasWindow : Bool) (itemCount : Nat) :
    (hasWindow = false ∨ itemCount = 0) → canShowSharePicker hasWindow itemCount = false := by
  unfold canShowSharePicker
  intro h
  cases hasWindow <;> cases itemCount <;> simp at h ⊢

/-- `FrnSharePicker` reports completion exactly once: clearing `_events` makes any repeat
    callback a no-op. -/
def dispatchOnce (pending : Bool) : Bool × Bool :=
  (false, pending)

theorem frn_share_picker_reports_once (pending : Bool) :
    (dispatchOnce (dispatchOnce pending).1).2 = false := by
  cases pending <;> rfl

end FerroLean.Native.FerroUINative.SharePicker
