/-!
  # FerroLean.Src.FerroUIDawn.Root
-/

namespace FerroLean.Src.FerroUIDawn.Root

/-- Whether a Graphite/Dawn context permits blocking CPU↔GPU synchronization.
    Non-yielding WebGPU/Browser contexts (`isYielding = false`, Skia `fNeverYieldToWebGPU`)
    strictly forbid blocking waits and require asynchronous polling/readback. -/
def dawnAllowsBlockingSync (isYielding : Bool) : Bool := isYielding

theorem dawn_yielding_mode_forbids_blocking_sync :
    dawnAllowsBlockingSync false = false ∧ dawnAllowsBlockingSync true = true := by
  decide

/-- Frame-ring slot advance stays strictly inside `[0, count)` for every positive ring size. -/
def dawnNextFrameSlot (cur count : Nat) : Nat := (cur + 1) % count

theorem dawn_frame_ring_bounded (cur count : Nat) (hCount : 0 < count) :
    dawnNextFrameSlot cur count < count := by
  unfold dawnNextFrameSlot
  exact Nat.mod_lt _ hCount

/-- `DawnTextureFormat::to_unorm` normalizes sRGB tags (`1 -> 0`, `3 -> 2`) idempotently. -/
def dawnFormatToUnorm (fmt : Nat) : Nat :=
  match fmt with
  | 1 => 0
  | 3 => 2
  | other => other

theorem dawn_texture_format_to_unorm_idempotent (fmt : Nat) :
    dawnFormatToUnorm (dawnFormatToUnorm fmt) = dawnFormatToUnorm fmt := by
  cases fmt with
  | zero => rfl
  | succ n =>
    cases n with
    | zero => rfl
    | succ m =>
      cases m with
      | zero => rfl
      | succ k =>
        cases k with
        | zero => rfl
        | succ _ => rfl

end FerroLean.Src.FerroUIDawn.Root
