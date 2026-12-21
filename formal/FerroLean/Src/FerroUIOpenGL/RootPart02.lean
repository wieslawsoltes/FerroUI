/-!
  # FerroLean.Src.FerroUIOpenGL.RootPart02
-/

namespace FerroLean.Src.FerroUIOpenGL.RootPart02

structure RetireQueue where
  closed : Bool
  textures : List Nat
  quarantine : List Nat
  deriving DecidableEq

def RetireQueue.close (q : RetireQueue) : RetireQueue :=
  ⟨true, [], q.textures ++ q.quarantine⟩

def RetireQueue.retire (q : RetireQueue) (t : Nat) : RetireQueue :=
  if q.closed then ⟨true, [], t :: q.quarantine⟩ else ⟨false, t :: q.textures, q.quarantine⟩

theorem shared_gl_texture_retirement_closed_invariant (q : RetireQueue) (t : Nat) :
    q.close.closed = true ∧
    q.close.textures = [] ∧
    (q.close.retire t).textures = [] ∧
    (q.close.retire t).quarantine.length = q.textures.length + q.quarantine.length + 1 := by
  simp [RetireQueue.close, RetireQueue.retire]

end FerroLean.Src.FerroUIOpenGL.RootPart02
