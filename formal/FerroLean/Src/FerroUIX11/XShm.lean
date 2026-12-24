/-!
  # FerroLean.Src.FerroUIX11.XShm
-/

namespace FerroLean.Src.FerroUIX11.XShm

structure ShmImg where
  disposed : Bool
  seg : Nat
  deriving DecidableEq

def ShmImg.dispose (s : ShmImg) : Bool × ShmImg :=
  if s.disposed then (false, s) else (true, ⟨true, 0⟩)

theorem x11_shm_map_length_aligned_and_dispose_idempotent (s : ShmImg) (w h : Nat) :
    (w * 4 * h) % 4 = 0 ∧
    (s.dispose.2).disposed = true ∧
    (s.dispose.2).dispose.1 = false ∧
    (s.dispose.2).dispose.2 = s.dispose.2 := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · have : w * 4 * h = (w * h) * 4 := by simp [Nat.mul_comm, Nat.mul_assoc, Nat.mul_left_comm]
    rw [this]; exact Nat.mul_mod_left _ _
  · cases s with | mk d seg => cases d <;> simp [ShmImg.dispose]
  · cases s with | mk d seg => cases d <;> simp [ShmImg.dispose]
  · cases s with | mk d seg => cases d <;> simp [ShmImg.dispose]

end FerroLean.Src.FerroUIX11.XShm
