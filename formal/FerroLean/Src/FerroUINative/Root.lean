/-!
  # FerroLean.Src.FerroUINative.Root
-/

namespace FerroLean.Src.FerroUINative.Root

-- 24. src/FerroUI.Native (`deferred_framebuffer.rs:L35-46`)
def deferredFbByteLen (w h : Int) : Nat := (max 0 w).toNat * (max 0 h).toNat * 4

theorem native_deferred_framebuffer_bgra8_aligned4 (w h : Int) :
    4 ∣ deferredFbByteLen w h ∧
    (0 ≤ w → 0 ≤ h → deferredFbByteLen w h = w.toNat * h.toNat * 4) := by
  unfold deferredFbByteLen
  refine ⟨⟨(max 0 w).toNat * (max 0 h).toNat, by omega⟩, ?_⟩
  intro hw hh
  have h1 : max 0 w = w := by omega
  have h2 : max 0 h = h := by omega
  rw [h1, h2]

end FerroLean.Src.FerroUINative.Root
