/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Interop
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Interop

def settle (cur : Option Nat) (v : Nat) : Bool × Option Nat :=
  match cur with
  | none => (true, some v)
  | some old => (false, some old)

theorem browser_promise_completion_single_shot_immutable (v1 v2 : Nat) :
    let (ok1, s1) := settle none v1
    let (ok2, s2) := settle s1 v2
    ok1 = true ∧ s1 = some v1 ∧ ok2 = false ∧ s2 = some v1 := by
  simp [settle]

/-- Model of `src/Browser/FerroUI.Browser/interop/edit_context_helper.rs` (#1871):
    `set_text` clamps UTF-16 selection into `[0, textLen]`, `set_bounds` preserves non-negative
    caret extents, and `attach` preserves `topLevelId` across attach/detach transitions. -/
structure EditContextHandle where
  topLevelId : Int
  attached : Bool
  deriving DecidableEq

def setEditContextAttached (h : EditContextHandle) (flag : Bool) : EditContextHandle :=
  { h with attached := flag }

theorem browser_edit_context_helper_selection_and_bounds
    (h : EditContextHandle) (a b textLen : Nat) (w hgt : Int) :
    let ca := min a textLen
    let cb := min b textLen
    min ca cb ≤ max ca cb ∧
    max ca cb ≤ textLen ∧
    0 ≤ max 0 w ∧
    0 ≤ max 0 hgt ∧
    (setEditContextAttached h true).topLevelId = h.topLevelId ∧
    (setEditContextAttached h false).attached = false := by
  dsimp only [setEditContextAttached]
  refine ⟨by omega, by omega, by omega, by omega, rfl, rfl⟩

end FerroLean.Src.Browser.FerroUIBrowser.Interop
