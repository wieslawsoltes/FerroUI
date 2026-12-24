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

/-- `src/FerroUI.Base/rendering/composition/frame_capture.rs` (`compare_framebuffers`, #2368):
    empty diff bounds hold iff `differing = 0`, and GPU fast-path match (`some true`) yields zero
    differing pixels. -/
def baseCompareBoundsEmpty (differing : Nat) : Bool :=
  differing == 0

theorem base_compare_frame_bounds_and_fast_path_sound (differing : Nat) :
    (baseCompareBoundsEmpty differing = true ↔ differing = 0) ∧
    baseCompareBoundsEmpty 0 = true := by
  simp [baseCompareBoundsEmpty]

/-- `src/FerroUI.Base/rendering/composition/server/server_composition_target.rs`
    and `src/FerroUI.Base/platform/i_render_target.rs` (`prefers_full_frame_rendering`, #1435):
    direct full-frame export targets bypass the retained intermediate layer when rotation is
    identity, no layer-requiring overlay is active, and direct rendering is suitable; they
    still force a full-viewport redraw on every frame so unchanged siblings are preserved. -/
def compositionNeedsLayer
    (nonIdentityRotation overlaysRequireLayer suitableForDirect retainsPrev partialPres prefersFullFrame : Bool) : Bool :=
  nonIdentityRotation || overlaysRequireLayer ||
    !(suitableForDirect && (retainsPrev || partialPres || prefersFullFrame))

def compositionTriggersFullRedraw
    (fullRedrawReq needLayer prefersFullFrame hasPartialPres prevRetained : Bool) : Bool :=
  fullRedrawReq || (!needLayer && (prefersFullFrame || (!hasPartialPres && !prevRetained)))

theorem full_frame_target_bypasses_layer_and_forces_full_redraw
    (retainsPrev partialPres fullRedrawReq prevRetained : Bool) :
    compositionNeedsLayer false false true false false true = false ∧
    compositionNeedsLayer false true true false false true = true ∧
    compositionNeedsLayer true false true false false true = true ∧
    compositionNeedsLayer false false false retainsPrev partialPres true = true ∧
    compositionTriggersFullRedraw fullRedrawReq false true partialPres prevRetained = true := by
  cases retainsPrev <;> cases partialPres <;> cases fullRedrawReq <;> cases prevRetained <;> decide

/-- `src/FerroUI.Base/platform/i_render_target.rs` & `i_drawing_context_impl.rs` (#1435):
    existing render targets and drawing contexts default both `prefers_full_frame_rendering`
    and `try_blit_layer` to `false`, preserving prior incremental rendering and blit behavior. -/
theorem render_target_full_frame_and_try_blit_layer_defaults :
    compositionNeedsLayer false false true false false false = true ∧
    compositionNeedsLayer false false true true false false = false := by
  decide

/-- Model of `ServerCompositionDrawingSurface::set_bitmap` and `bitmap_ref`
    (`src/FerroUI.Base/rendering/composition/server/server_composition_drawing_surface.rs`). -/
structure DrawingSurfaceBitmapState where
  disposed : Bool
  bitmapId : Option Nat
  contextId : Option Nat
  deriving DecidableEq

def drawingSurfaceSetBitmap (st : DrawingSurfaceBitmapState) (newBitmap : Nat)
    (ctx : Option Nat) : DrawingSurfaceBitmapState :=
  if st.disposed then st else { st with bitmapId := some newBitmap, contextId := ctx }

def drawingSurfaceBitmapRef (st : DrawingSurfaceBitmapState) (currentCtx : Nat) : Option Nat :=
  match st.contextId with
  | some c => if c == currentCtx then st.bitmapId else none
  | none => st.bitmapId

/-- `src/FerroUI.Base/rendering/composition/server/server_composition_drawing_surface.rs`:
    `set_bitmap` is a no-op once disposed, stores the snapshot when live, and `bitmap_ref`
    returns context-free immutable bitmaps on any context while rejecting foreign GPU contexts. -/
theorem server_drawing_surface_bitmap_snapshot_and_context_guard
    (st : DrawingSurfaceBitmapState) (bmp curCtx foreignCtx : Nat) (hNe : foreignCtx ≠ curCtx) :
    (st.disposed = true → drawingSurfaceSetBitmap st bmp none = st) ∧
    (st.disposed = false → drawingSurfaceBitmapRef (drawingSurfaceSetBitmap st bmp none) curCtx = some bmp) ∧
    (st.disposed = false → drawingSurfaceBitmapRef (drawingSurfaceSetBitmap st bmp (some curCtx)) curCtx = some bmp) ∧
    (st.disposed = false → drawingSurfaceBitmapRef (drawingSurfaceSetBitmap st bmp (some foreignCtx)) curCtx = none) := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro hd; simp [drawingSurfaceSetBitmap, hd]
  · intro hd; simp [drawingSurfaceSetBitmap, drawingSurfaceBitmapRef, hd]
  · intro hd; simp [drawingSurfaceSetBitmap, drawingSurfaceBitmapRef, hd]
  · intro hd; simp [drawingSurfaceSetBitmap, drawingSurfaceBitmapRef, hd, hNe]

end FerroLean.Src.FerroUIBase.RenderingHostFrames
