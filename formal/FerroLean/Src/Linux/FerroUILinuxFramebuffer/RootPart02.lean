/-!
  # FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart02
-/

namespace FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart02

def enqueueBurst : Nat → Nat → Nat × Nat
  | qLen, 0 => (qLen, 0)
  | qLen, n + 1 =>
    let q1 := qLen + 1
    let sched := if q1 = 1 then 1 else 0
    let (qEnd, sRest) := enqueueBurst q1 n
    (qEnd, sched + sRest)

theorem enqueue_burst_nonempty (q n : Nat) (hq : 0 < q) :
    (enqueueBurst q n).2 = 0 := by
  induction n generalizing q with
  | zero => rfl
  | succ k ih =>
    unfold enqueueBurst
    have hne : q + 1 ≠ 1 := by omega
    simp only [hne, ↓reduceIte, Nat.zero_add]
    exact ih (q + 1) (by omega)

theorem raw_event_grouper_dispatch_coalesces_bursts_to_one (n : Nat) (hn : 0 < n) :
    (enqueueBurst 0 n).2 = 1 := by
  cases n with
  | zero => omega
  | succ k =>
    unfold enqueueBurst
    simp only [Nat.zero_add, ↓reduceIte]
    have h0 := enqueue_burst_nonempty 1 k (by decide)
    omega

end FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart02
