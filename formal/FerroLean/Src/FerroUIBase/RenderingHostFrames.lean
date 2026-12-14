/-!
  # FerroLean.Src.FerroUIBase.RenderingHostFrames

  Formal models of host clock precedence in `Compositor`
  (`src/FerroUI.Base/rendering/composition/compositor.rs`, #2260) and frame capture error
  classification (`src/FerroUI.Base/rendering/composition/frame_capture.rs`, #2262).
-/

namespace FerroLean.Src.FerroUIBase.RenderingHostFrames

/-- Clock source selected by `Compositor::with_render_thread` / `Compositor::with_scheduler`:
    explicit argument overrides the service-locator `SharedCompositorClock`, which overrides the
    default platform clock (#2260). -/
inductive CompositorClockSource
  | explicit
  | hostLocator
  | platformDefault
  deriving DecidableEq, Repr

def resolveCompositorClock (hasExplicit hasLocatorClock : Bool) : CompositorClockSource :=
  if hasExplicit then .explicit
  else if hasLocatorClock then .hostLocator
  else .platformDefault

theorem compositor_host_clock_locator_precedence (hasLocatorClock : Bool) :
    resolveCompositorClock true hasLocatorClock = .explicit ∧
    resolveCompositorClock false true = .hostLocator ∧
    resolveCompositorClock false false = .platformDefault := by
  cases hasLocatorClock <;> exact ⟨rfl, rfl, rfl⟩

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

end FerroLean.Src.FerroUIBase.RenderingHostFrames
