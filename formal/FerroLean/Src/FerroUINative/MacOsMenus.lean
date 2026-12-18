/-!
  # src/FerroUI.Native :: `mac_os_platform_menu.rs`, `mac_os_text_menu.rs` (#1858)

  Sentinel `ROOT = -1` separation from non-negative item IDs and 7-command text menu
  bitmask mapping.
-/

namespace FerroLean.Src.FerroUINative.MacOsMenus

def rootParentId : Int := -1

/-- `mac_os_platform_menu.rs`: `ROOT = -1` never collides with any non-negative menu item ID. -/
theorem mac_menu_root_distinct_from_items (id : Nat) :
    (id : Int) ≠ rootParentId := by
  unfold rootParentId
  omega

/-- `mac_os_text_menu.rs`: the 7 text menu commands (`0..6`) produce distinct bit positions. -/
def textMenuCommandBits : List Nat := [0, 1, 2, 3, 4, 5, 6]

theorem mac_text_menu_command_bits_distinct :
    textMenuCommandBits.length = 7 ∧
    textMenuCommandBits.Nodup ∧
    (textMenuCommandBits.map (fun b => 1 <<< b)).Nodup := by
  decide

end FerroLean.Src.FerroUINative.MacOsMenus
