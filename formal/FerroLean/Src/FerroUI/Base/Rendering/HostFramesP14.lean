/-!
  # FerroLean.Src.FerroUI.Base.Rendering.HostFramesP14

  Formal model of host-paced rendering (`src/FerroUI.Base/rendering/host_frames.rs`, PR #2113/#2129):
  - `OnceLock` single-installation monotonicity (`install` and `set_clock` succeed strictly once
    and preserve the first installed timer/clock forever).
  - `HostRenderTimer::frame` returns `false` cleanly when no render loop is attached (`tick = none`).
  - `HostRenderTimer::set_tick(some _)` sets `wants_frame = true` and schedules a host frame request.
-/

namespace FerroLean.Src.FerroUI.Base.Rendering.HostFramesP14

/-- Process-global `OnceLock` state (`TIMER` / `CLOCK`). -/
def onceInstall {α : Type} (cur : Option α) (next : α) : Option α × Bool :=
  match cur with
  | none => (some next, true)
  | some prev => (some prev, false)

/-- `HostRenderTimer` state: whether a tick callback is installed and how many host frame requests were emitted. -/
structure HostTimerState where
  hasTick : Bool
  requests : Nat
  deriving DecidableEq, Repr

def hostSetTick (s : HostTimerState) (attach : Bool) : HostTimerState :=
  { hasTick := attach, requests := if attach then s.requests + 1 else s.requests }

def hostRunFrame (s : HostTimerState) (detachDuringTick : Bool) : HostTimerState × Bool :=
  if !s.hasTick then (s, false)
  else
    let after := { s with hasTick := !detachDuringTick }
    (after, after.hasTick)

theorem host_render_timer_once_install_and_idle_frame_safety
    (first second : Nat) (s : HostTimerState) :
    (onceInstall (none : Option Nat) first = (some first, true)) ∧
    (onceInstall (some first) second = (some first, false)) ∧
    (hostRunFrame { s with hasTick := false } false = ({ s with hasTick := false }, false)) ∧
    ((hostSetTick s true).hasTick = true ∧ (hostSetTick s true).requests = s.requests + 1) := by
  unfold onceInstall hostRunFrame hostSetTick
  exact ⟨rfl, rfl, rfl, ⟨rfl, rfl⟩⟩

/-- Frame capture error classification (`src/FerroUI.Base/rendering/composition/frame_capture.rs`, PR #2262):
    `disposed = true` or missing server target ALWAYS returns `notReady` fail-closed without rendering;
    unsupported backend returns `notSupported`. -/
inductive FrameCaptureOutcome
  | captured
  | notReady
  | notSupported
  deriving DecidableEq, Repr

def evalFrameCapture (disposed serverExists backendSupports : Bool) : FrameCaptureOutcome :=
  if disposed then .notReady
  else if !serverExists then .notReady
  else if !backendSupports then .notSupported
  else .captured

theorem frame_capture_disposed_and_missing_target_fail_closed (serverExists backendSupports : Bool) :
    evalFrameCapture true serverExists backendSupports = .notReady ∧
    evalFrameCapture false false backendSupports = .notReady ∧
    evalFrameCapture false true false = .notSupported ∧
    evalFrameCapture false true true = .captured := by
  cases serverExists <;> cases backendSupports <;> decide

end FerroLean.Src.FerroUI.Base.Rendering.HostFramesP14
