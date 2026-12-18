/-!
  # src/iOS/FerroUI.iOS :: `ios_platform_menu.rs` (#1861)

  iOS platform menu action identifier roundtrip and adoption grace period bounds.
-/

namespace FerroLean.Src.IOS.FerroUIIOS.PlatformMenu

def adoptionGraceMs : Nat := 750

/-- `ios_platform_menu.rs`: structured model of `ACTION_PREFIX ++ item_id` action identifiers. -/
structure ActionId where
  prefixStr : String
  itemId : Nat
  deriving DecidableEq, Repr

def encodeActionId (id : Nat) : ActionId := ⟨"ferroui.menu.", id⟩

def decodeActionId (aid : ActionId) : Option Nat :=
  if aid.prefixStr == "ferroui.menu." then some aid.itemId else none

theorem ios_menu_adoption_grace_bounded :
    0 < adoptionGraceMs ∧ adoptionGraceMs < 1000 := by
  decide

theorem ios_menu_action_id_injective (a b : Nat) (h : a ≠ b) :
    decodeActionId (encodeActionId a) = some a ∧
    encodeActionId a ≠ encodeActionId b := by
  refine ⟨rfl, ?_⟩
  intro heq
  apply h
  injection heq

end FerroLean.Src.IOS.FerroUIIOS.PlatformMenu
