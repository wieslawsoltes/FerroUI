/-!
# macOS Metal Live-Resize Presentation Protocol (`native/FerroUI.Native/src/OSX/metal.mm`)

Formalizes `FrnMetalRenderTarget`'s live-resize and deferred `presentsWithTransaction`
teardown protocol (`SetInLiveResize`, `BeginDrawing`, `EndMainThreadTransaction`, and
`IsReadyForCurrentThread`):
1. Ending live resize clears `_inLiveResize` immediately while keeping
   `_pendingMainThreadTransaction = true` and `presentsWithTransaction = YES`, so
   background frames stay gated until the deferred main-queue completion runs.
2. If AppKit invokes a synchronous final paint (`updateLayer` -> `BeginDrawing` ->
   `EndMainThreadTransaction`) before the main queue turns (e.g. zoom/restore), the
   new paint advances `_transactionGeneration` (invalidating the earlier completion)
   and schedules its own completion, which releases `presentsWithTransaction` and
   unblocks background rendering once the main queue turns.
3. If a subsequent live resize starts (`SetInLiveResize(true)`) before the deferred
   completion executes, the generation and `_inLiveResize` guards reject the stale
   completion and keep presentation transactional.
-/

namespace FerroLean.Native.FerroUINative.MetalLiveResizeDeep

structure MetalTargetState where
  inLiveResize : Bool
  pendingSizeChanged : Bool
  pendingMainThreadTransaction : Bool
  presentsWithTransaction : Bool
  transactionGeneration : Nat
  deriving DecidableEq, Repr

def isReadyForBackground (s : MetalTargetState) : Bool :=
  !s.inLiveResize && !s.pendingSizeChanged && !s.pendingMainThreadTransaction

def setInLiveResizeTrue (s : MetalTargetState) : MetalTargetState :=
  { s with
    inLiveResize := true
    transactionGeneration := s.transactionGeneration + 1
    pendingMainThreadTransaction := true
    presentsWithTransaction := true }

def endMainThreadTransactionGen (s : MetalTargetState) : Option Nat :=
  if s.inLiveResize then none else some s.transactionGeneration

def setInLiveResizeFalse (s : MetalTargetState) : MetalTargetState × Option Nat :=
  let s' : MetalTargetState :=
    { s with
      pendingMainThreadTransaction := true
      inLiveResize := false
      transactionGeneration := s.transactionGeneration + 1 }
  (s', endMainThreadTransactionGen s')

def beginMainThreadDrawing (s : MetalTargetState) : MetalTargetState :=
  { s with
    pendingSizeChanged := false
    transactionGeneration := s.transactionGeneration + 1
    pendingMainThreadTransaction := true
    presentsWithTransaction := true }

def runMainQueueCompletion (s : MetalTargetState) (gen : Option Nat) : MetalTargetState :=
  match gen with
  | none => s
  | some g =>
      if !s.inLiveResize && s.transactionGeneration == g then
        { s with
          presentsWithTransaction := false
          pendingMainThreadTransaction := false }
      else
        s

theorem metal_end_live_resize_gates_background_until_main_queue (s : MetalTargetState) :
    let s0 := setInLiveResizeTrue s
    let (s1, gen1) := setInLiveResizeFalse s0
    let s2 := runMainQueueCompletion s1 gen1
    s1.inLiveResize = false ∧
    s1.pendingMainThreadTransaction = true ∧
    s1.presentsWithTransaction = true ∧
    isReadyForBackground s1 = false ∧
    gen1 = some s1.transactionGeneration ∧
    s2.presentsWithTransaction = false ∧
    s2.pendingMainThreadTransaction = false := by
  simp [setInLiveResizeTrue, setInLiveResizeFalse, endMainThreadTransactionGen,
    runMainQueueCompletion, isReadyForBackground]

theorem metal_zoom_restore_synchronous_paint_releases_presentation (s : MetalTargetState) :
    let s0 := setInLiveResizeTrue s
    let (s1, gen1) := setInLiveResizeFalse s0
    let s2 := beginMainThreadDrawing s1
    let gen2 := endMainThreadTransactionGen s2
    let s3 := runMainQueueCompletion s2 gen1
    let s4 := runMainQueueCompletion s3 gen2
    gen2 = some s2.transactionGeneration ∧
    s3.presentsWithTransaction = true ∧
    s3.pendingMainThreadTransaction = true ∧
    s4.presentsWithTransaction = false ∧
    s4.pendingMainThreadTransaction = false ∧
    isReadyForBackground s4 = true := by
  have hne : (s.transactionGeneration + 1 + 1 + 1 == s.transactionGeneration + 1 + 1) = false := by
    simp [Nat.ne_of_gt]
  simp [setInLiveResizeTrue, setInLiveResizeFalse, beginMainThreadDrawing,
    endMainThreadTransactionGen, runMainQueueCompletion, isReadyForBackground, hne]

theorem metal_restarted_live_resize_protected_from_stale_completion (s : MetalTargetState) :
    let s0 := setInLiveResizeTrue s
    let (s1, gen1) := setInLiveResizeFalse s0
    let s2 := setInLiveResizeTrue s1
    let s3 := runMainQueueCompletion s2 gen1
    s3 = s2 ∧
    s3.inLiveResize = true ∧
    s3.presentsWithTransaction = true ∧
    isReadyForBackground s3 = false := by
  simp [setInLiveResizeTrue, setInLiveResizeFalse, endMainThreadTransactionGen,
    runMainQueueCompletion, isReadyForBackground]

end FerroLean.Native.FerroUINative.MetalLiveResizeDeep
