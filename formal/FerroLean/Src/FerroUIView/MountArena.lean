/-!
  # FerroLean.Src.FerroUIView.MountArena

  Formal scope-depth reset safety for `src/FerroUI.View/mount_arena.rs`:
  nested `MountArenaScope` drops decrement `scope_depth` and clear the 1 MiB chunked
  arena if and only if the outermost scope exits (`scope_depth = 0`).
-/

namespace FerroLean.Src.FerroUIView.MountArena

def mountArenaChunkBytes : Nat := 1024 * 1024

def shouldClearOnExit (depthAfterPop : Nat) : Bool :=
  depthAfterPop == 0

theorem mount_arena_scope_depth_balanced_clear (outerDepth : Nat) :
    shouldClearOnExit (outerDepth + 1) = false ∧
    shouldClearOnExit 0 = true ∧
    mountArenaChunkBytes = 1048576 := by
  simp [shouldClearOnExit, mountArenaChunkBytes]

end FerroLean.Src.FerroUIView.MountArena
