/-!
  # src/FerroUI.CApi :: `capture.rs` (#2257)

  The capture of a shown window in the area `capture`: `ferro_window_capture_png` checks the window
  (`capture_shown`), then asks its composition target for the frame of the next batch and waits for
  the answer until a deadline `TIMEOUT` (10 seconds) away (`frame_of`). Each answer either ends the
  call with a status or, for a target that had no frame after a real wait, asks again for the next
  frame. A backend that cannot read back is `FERRO_NOT_SUPPORTED`: there is no other renderer to fall
  back to.
-/

namespace FerroLean.Src.FerroUICApi.FrameCapture

/-- `FerroStatus` codes of `src/FerroUI.CApi/lib.rs` the capture returns. -/
def ferroOk : Int := 0
def ferroError : Int := -1
def ferroNotSupported : Int := -12
def ferroInvalidState : Int := -13

/-- `TIMEOUT` of `capture.rs`, in seconds: the deadline of one call. -/
def timeoutSeconds : Nat := 10

/-- What the task of one request held after the wait (`task.take_result()`): a frame, a
    `FrameCaptureError` of either kind, another error of the job, or no answer yet. -/
inductive Answer
  | frame
  | notReady
  | notSupported
  | other
  | pending
  deriving DecidableEq, Repr

/-- One request of `frame_of`: the answer, whether the task had completed before the wait
    (`at_once`), and whether the deadline had passed when the answer was read. -/
structure Step where
  answer : Answer
  atOnce : Bool
  expired : Bool
  deriving DecidableEq, Repr

/-- The result of one request: `some status` ends the call, `none` asks again for the next frame. -/
def stepResult (s : Step) : Option Int :=
  match s.answer with
  | .frame => some ferroOk
  | .other => some ferroError
  | .notSupported => some ferroNotSupported
  | .pending => some (if s.expired then ferroError else ferroInvalidState)
  | .notReady => if s.atOnce || s.expired then some ferroInvalidState else none

/-- `frame_of` over the requests it makes: the status of the first one that ends the call, `none`
    while every request so far asked again. -/
def frameOf : List Step → Option Int
  | [] => none
  | s :: rest => match stepResult s with
    | some status => some status
    | none => frameOf rest

/-- The number of requests `frame_of` makes for the given answers: one, and one more for every
    request that asked again. -/
def requests : List Step → Nat
  | [] => 0
  | s :: rest => match stepResult s with
    | some _ => 1
    | none => 1 + requests rest

/-- `src/FerroUI.CApi/capture.rs` (L23, L55-L98): the deadline is 10 seconds, and once it has passed
    every answer ends the call: the loop never asks again after the deadline. -/
theorem capi_capture_timeout_bound (answer : Answer) (atOnce : Bool) :
    timeoutSeconds = 10 ∧
    (stepResult ⟨answer, atOnce, true⟩).isSome ∧
    stepResult ⟨.pending, false, true⟩ = some ferroError ∧
    stepResult ⟨.notReady, false, true⟩ = some ferroInvalidState := by
  refine ⟨rfl, ?_, rfl, rfl⟩
  cases answer <;> cases atOnce <;> rfl

/-- `src/FerroUI.CApi/capture.rs` (L55-L98): a request is asked again exactly when the target had no
    frame (`NotReady`) after a real wait (the task was not complete before it) and the deadline has
    not passed; a target that fails at once is not asked again. -/
theorem capi_capture_retry_only_after_a_real_wait (s : Step) :
    (stepResult s = none ↔ (s.answer = .notReady ∧ s.atOnce = false ∧ s.expired = false)) ∧
    stepResult ⟨.notReady, true, false⟩ = some ferroInvalidState ∧
    requests [⟨.notReady, true, false⟩, ⟨.frame, false, false⟩] = 1 ∧
    frameOf [⟨.notReady, false, false⟩, ⟨.frame, false, false⟩] = some ferroOk ∧
    requests [⟨.notReady, false, false⟩, ⟨.frame, false, false⟩] = 2 := by
  refine ⟨?_, rfl, rfl, rfl, rfl⟩
  obtain ⟨answer, atOnce, expired⟩ := s
  cases answer <;> cases atOnce <;> cases expired <;> simp [stepResult]

/-- `src/FerroUI.CApi/capture.rs` (L80-L95): the answers map to distinct failures; `NotSupported` is
    `FERRO_NOT_SUPPORTED` whenever it comes, a frame is `FERRO_OK`, and another error of the job is
    `FERRO_ERROR`. -/
theorem capi_capture_answers_map_to_status (atOnce expired : Bool) :
    stepResult ⟨.notSupported, atOnce, expired⟩ = some ferroNotSupported ∧
    stepResult ⟨.frame, atOnce, expired⟩ = some ferroOk ∧
    stepResult ⟨.other, atOnce, expired⟩ = some ferroError ∧
    ([ferroOk, ferroError, ferroNotSupported, ferroInvalidState] : List Int).Nodup := by
  refine ⟨rfl, rfl, rfl, by decide⟩

/-- The checks of `capture_shown` before the first request: a window that is not shown, a window that
    does not render through a composition target, and a platform whose loop cannot run inside a call.
    `none` goes on to `frame_of`. -/
def shownChecks (visible compositing runLoops : Bool) : Option Int :=
  if !visible then some ferroInvalidState
  else if !compositing then some ferroNotSupported
  else if !runLoops then some ferroNotSupported
  else none

/-- `src/FerroUI.CApi/capture.rs` (L27-L50): a window that is not shown is `FERRO_INVALID_STATE`
    before anything else; a window that cannot be waited for is `FERRO_NOT_SUPPORTED`; only a shown,
    composited window on a loop that can run inside the call is asked for its frame. -/
theorem capi_capture_shown_window_checks (compositing runLoops : Bool) :
    shownChecks false compositing runLoops = some ferroInvalidState ∧
    shownChecks true false runLoops = some ferroNotSupported ∧
    shownChecks true true false = some ferroNotSupported ∧
    shownChecks true true true = none := by
  cases compositing <;> cases runLoops <;> exact ⟨rfl, rfl, rfl, rfl⟩

/-- `src/FerroUI.CApi/app.rs` (`headless_platform`, #2257): `FERROUI_HEADLESS=1` turns on glyph
    outlines (`set_text_as_outlines(true)`) with unhinted antialiased rendering and aligned
    baselines, matching `ferro_headless_init` so headless captures do not depend on the OS text
    rasterizer. -/
structure HeadlessTextConfig where
  textAsOutlines : Bool
  unhinted : Bool
  alignedBaseline : Bool
  deriving DecidableEq, Repr

def headlessEnvTextConfig : HeadlessTextConfig :=
  { textAsOutlines := true, unhinted := true, alignedBaseline := true }

def headlessApiTextConfig : HeadlessTextConfig :=
  { textAsOutlines := true, unhinted := true, alignedBaseline := true }

theorem capi_headless_env_enables_os_independent_text_outlines :
    headlessEnvTextConfig = headlessApiTextConfig ∧
    headlessEnvTextConfig.textAsOutlines = true ∧
    headlessEnvTextConfig.unhinted = true ∧
    headlessEnvTextConfig.alignedBaseline = true := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- Tight bounding box model of `compare_framebuffers` / `ferro_window_compare_frame` (#2368). -/
structure DiffBounds where
  x : Nat
  y : Nat
  width : Nat
  height : Nat
  deriving DecidableEq, Repr

def computeDiffBounds (differing minX minY maxX maxY : Nat) : DiffBounds :=
  if differing = 0 then ⟨0, 0, 0, 0⟩
  else ⟨minX, minY, maxX - minX + 1, maxY - minY + 1⟩

/-- `src/FerroUI.Base/rendering/composition/frame_capture.rs` (`compare_framebuffers`, #2368):
    `diff_bounds` is `(0, 0, 0, 0)` iff `differing_pixels = 0`, and strictly positive in both width
    and height whenever `differing_pixels > 0`. -/
theorem capi_compare_frame_bounds_empty_iff_zero_diffs
    (differing minX minY maxX maxY : Nat) :
    (computeDiffBounds differing minX minY maxX maxY = ⟨0, 0, 0, 0⟩ ↔ differing = 0) ∧
    (differing > 0 →
      (computeDiffBounds differing minX minY maxX maxY).width > 0 ∧
      (computeDiffBounds differing minX minY maxX maxY).height > 0) := by
  constructor
  · constructor
    · intro h
      by_cases hz : differing = 0
      · exact hz
      · simp [computeDiffBounds, hz] at h
    · intro hz
      simp [computeDiffBounds, hz]
  · intro hpos
    have hz : differing ≠ 0 := Nat.ne_of_gt hpos
    simp [computeDiffBounds, hz]

/-- Tile-max GPU reduction model for `SurfaceRenderTarget::compare_frame_matches_on_gpu` (#2368):
    reducing pixel difference flags (`Bool`) via logical OR across tiles is `false` iff every pixel
    matched (`false`). -/
def tileMaxDiff (pixels : List Bool) : Bool :=
  pixels.any id

theorem capi_compare_frame_gpu_tile_reduction_sound (pixels : List Bool) :
    tileMaxDiff pixels = false ↔ ∀ p ∈ pixels, p = false := by
  simp [tileMaxDiff, List.any_eq_false]

end FerroLean.Src.FerroUICApi.FrameCapture
