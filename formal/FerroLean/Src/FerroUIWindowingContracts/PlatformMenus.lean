/-!
  # src/FerroUI.Base :: `platform/i_platform_menu_impl.rs` (#1857)

  The platform menus optional feature of a top level: the three menu kinds
  (`PlatformMenuKind`), the three toggle types (`PlatformMenuToggleType`),
  and the fail-closed default `IPlatformMenuImpl` behavior.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.PlatformMenus

inductive MenuKind
  | pointer | keyboard | touch
  deriving DecidableEq, Repr

def MenuKind.code : MenuKind → Nat
  | .pointer => 0 | .keyboard => 1 | .touch => 2

def MenuKind.ofCode : Nat → Option MenuKind
  | 0 => some .pointer | 1 => some .keyboard | 2 => some .touch | _ => none

inductive MenuToggleType
  | none | checkBox | radio
  deriving DecidableEq, Repr

def MenuToggleType.code : MenuToggleType → Nat
  | .none => 0 | .checkBox => 1 | .radio => 2

def MenuToggleType.ofCode : Nat → Option MenuToggleType
  | 0 => some .none | 1 => some .checkBox | 2 => some .radio | _ => Option.none

/-- `i_platform_menu_impl.rs`: `PlatformMenuKind` and `PlatformMenuToggleType`
    discriminants are contiguous `0..2` and roundtrip cleanly. -/
theorem menu_kind_and_toggle_codes_roundtrip (k : MenuKind) (t : MenuToggleType) (n : Nat) (h : 2 < n) :
    MenuKind.ofCode k.code = some k ∧
    MenuKind.ofCode n = Option.none ∧
    MenuToggleType.ofCode t.code = some t ∧
    MenuToggleType.ofCode n = Option.none := by
  refine ⟨by cases k <;> rfl, ?_, by cases t <;> rfl, ?_⟩
  · rcases n with _ | _ | _ | m
    · omega
    · omega
    · omega
    · rfl
  · rcases n with _ | _ | _ | m
    · omega
    · omega
    · omega
    · rfl

/-- Default `IPlatformMenuImpl::show` returns `false`, leaving drawn flyout fallback active. -/
def defaultShow (_entriesCount : Nat) : Bool := false
def opensDrawnMenu (shown : Bool) : Bool := !shown

theorem default_menu_show_fails_closed (n : Nat) :
    defaultShow n = false ∧ opensDrawnMenu (defaultShow n) = true := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIWindowingContracts.PlatformMenus
