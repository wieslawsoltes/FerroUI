/-!
  # native/FerroUI.Native :: `src/OSX/FrnMenuPresenter.{h,mm}`, `FrnPlatformMenu.{h,mm}`, `FrnTextMenu.{h,mm}` (#1858)

  Anchor geometry classification (point anchor vs rect anchor) and single-menu presenter
  handover invariants for AppKit menus.
-/

namespace FerroLean.Native.FerroUINative.OSXMenus

/-- `FrnMenuPresenter.{h,mm}`: a zero-area anchor opens as a context menu at the point;
    a positive-area anchor opens positioned below the rectangle. -/
def isPointAnchor (w h : Nat) : Bool := w == 0 && h == 0

theorem osx_menu_presenter_anchor_classification (w h : Nat) :
    isPointAnchor 0 0 = true ∧
    (w > 0 → isPointAnchor w h = false) ∧
    (h > 0 → isPointAnchor w h = false) := by
  refine ⟨rfl, ?_, ?_⟩
  · intro hw; simp [isPointAnchor, Nat.ne_of_gt hw]
  · intro hh; simp [isPointAnchor, Nat.ne_of_gt hh]

/-- `FrnPlatformMenu.{h,mm}` & `FrnTextMenu.{h,mm}`: hiding a closed menu is a no-op
    and starting a new model clears any previously active menu. -/
structure NativeMenuSlot where
  openMenu : Option Nat
  deriving DecidableEq, Repr

def beginModel (id : Nat) : NativeMenuSlot := ⟨some id⟩
def hideMenu : NativeMenuSlot := ⟨none⟩

theorem osx_native_menu_slot_begin_and_hide (id : Nat) :
    (beginModel id).openMenu = some id ∧ hideMenu.openMenu = none := ⟨rfl, rfl⟩

end FerroLean.Native.FerroUINative.OSXMenus
