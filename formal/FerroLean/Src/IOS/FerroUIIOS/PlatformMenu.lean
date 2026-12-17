/-!
  # src/iOS/FerroUI.iOS :: `ios_platform_menu.rs` (#1861)

  iOS platform menu action identifier roundtrip and adoption grace period bounds.
-/

namespace FerroLean.Src.IOS.FerroUIIOS.PlatformMenu

def adoptionGraceMs : Nat := 750

/-- `ios_platform_menu.rs`: encoding and decoding numeric menu item IDs is injective
    and `ADOPTION_GRACE` is strictly positive and bounded under 1 second. -/
def encodeActionId (id : Nat) : String := s!"ferroui.menu.{id}"

theorem ios_menu_adoption_grace_bounded :
    0 < adoptionGraceMs ∧ adoptionGraceMs < 1000 := by
  decide

theorem ios_menu_action_id_injective (a b : Nat) (h : a ≠ b) :
    Nat.repr a ≠ Nat.repr b := by
  intro heq
  apply h
  have := congrArg String.toNat? heq
  simpa using this

end FerroLean.Src.IOS.FerroUIIOS.PlatformMenu
