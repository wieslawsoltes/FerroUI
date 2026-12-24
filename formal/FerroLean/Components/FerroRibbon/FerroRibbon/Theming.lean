/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Theming
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Theming

def attachOwner (rc : Nat) : Bool × Nat := (decide (rc = 0), rc + 1)
def detachOwner (rc : Nat) : Bool × Nat := (decide (rc = 1), rc - 1)

theorem shared_theme_host_refcount_notify_edges_and_roundtrip (rc : Nat) :
    attachOwner 0 = (true, 1) ∧
    (attachOwner (rc + 1)).1 = false ∧
    detachOwner 1 = (true, 0) ∧
    (detachOwner (rc + 2)).1 = false ∧
    (detachOwner (attachOwner rc).2).2 = rc := by
  unfold attachOwner detachOwner
  simp

end FerroLean.Components.FerroRibbon.FerroRibbon.Theming
