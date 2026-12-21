/-!
  # src/FerroUI.Controls :: `menu_request.rs`, `platform_menu.rs` (#1857)

  Anchor precedence for context requests (pointer > placement > fallback) and
  platform menu open/close lifecycle invariants.
-/

namespace FerroLean.Src.FerroUIControls.PlatformMenu

inductive AnchorSource
  | pointer | placement | fallback
  deriving DecidableEq, Repr

/-- `menu_request.rs` (`context_request_anchor`): pointer position takes precedence
    over placement rect, which takes precedence over fallback rect. -/
def resolveAnchor (hasPointer hasPlacement : Bool) : AnchorSource :=
  if hasPointer then .pointer
  else if hasPlacement then .placement
  else .fallback

theorem context_request_anchor_precedence (hasPlacement : Bool) :
    resolveAnchor true hasPlacement = .pointer ∧
    resolveAnchor false true = .placement ∧
    resolveAnchor false false = .fallback := ⟨rfl, rfl, rfl⟩

/-- `platform_menu.rs`: only enabled items with a command or sub-menu are actionable;
    showing a menu when already open supersedes the prior active request. -/
structure MenuHostState where
  activeId : Option Nat
  closedCount : Nat
  deriving DecidableEq, Repr

def openMenu (s : MenuHostState) (id : Nat) : MenuHostState :=
  match s.activeId with
  | some _ => ⟨some id, s.closedCount + 1⟩
  | none => ⟨some id, s.closedCount⟩

def dismissMenu (s : MenuHostState) : MenuHostState :=
  match s.activeId with
  | some _ => ⟨none, s.closedCount + 1⟩
  | none => s

theorem platform_menu_open_dismiss_lifecycle (id1 id2 : Nat) :
    let s0 : MenuHostState := ⟨none, 0⟩
    let s1 := openMenu s0 id1
    let s2 := openMenu s1 id2
    let s3 := dismissMenu s2
    let s4 := dismissMenu s3
    s1.activeId = some id1 ∧ s2.activeId = some id2 ∧
    s2.closedCount = 1 ∧ s3.activeId = none ∧
    s3.closedCount = 2 ∧ s4 = s3 := by
  exact ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

end FerroLean.Src.FerroUIControls.PlatformMenu
