/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.Root
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.Root

-- 13. src/Dock/FerroDock.Ferro.Diagnostics (`dock_debug_overlay_manager.rs:L43-112`)
def trackDockUnique (tracked : List Nat) (id : Nat) : List Nat :=
  if id ∈ tracked then tracked else id :: tracked

theorem dock_diagnostics_overlay_no_duplicate_attach (tracked : List Nat) (id : Nat)
    (hnd : tracked.Pairwise (· ≠ ·)) :
    (trackDockUnique tracked id).Pairwise (· ≠ ·) := by
  unfold trackDockUnique
  split
  · exact hnd
  · rename_i hnot
    exact List.Pairwise.cons (fun y hy heq => hnot (heq ▸ hy)) hnd

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.Root
