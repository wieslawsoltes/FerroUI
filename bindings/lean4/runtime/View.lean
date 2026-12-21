import FerroUI.Abi.Types
import FerroUI.Abi.Core
import FerroUI.Abi.Frames
import FerroUI.Ids
import FerroUI.Frame
import FerroUI.Signals
import FerroUI.Handles
import FerroUI.Builders

/-!
  # FerroUI Declarative React-Like View Runtime & Hooks

  Provides:
  - **React-like Hooks** (`HookContext`, `useSignal`, `useState`, `useRef`, `useMemo`, `useMountEffect`,
    `batch`) matching `samples/SevenGuis/Hooks/*`
  - **Declarative Elm/React App Loop** (`App.runDeclarative`, `App.runComponent`, `App.runReactive`)
    backed by zero-copy `ferro_frame_commit_bytes` reconciliation
  - **Optional Window Screenshot Capture** (`captureWindowPng`, automatic `FERROUI_SHOT_PATH`
    support resolved lazily so apps that never capture pay zero binary size)
-/

namespace FerroUI

/-- Runtime hook storage enabling React-like `useSignal` / `useState` / `useRef` / `useMountEffect`
    inside Lean 4 functional components with cooperative batching. -/
structure HookContext where
  triggerRender : IO Unit
  batchScope : BatchScope
  cursor : IO.Ref Nat
  effectsRan : IO.Ref (Array Bool)

namespace HookContext

def create (triggerRender : IO Unit) : IO HookContext := do
  pure {
    triggerRender
    batchScope := ← BatchScope.create
    cursor := ← IO.mkRef 0
    effectsRan := ← IO.mkRef #[]
  }

def resetCursor (ctx : HookContext) : IO Unit :=
  ctx.cursor.set 0

/-- Create a stateful reactive `Signal α` bound to this component's re-render loop. -/
def useSignal {α : Type} (ctx : HookContext) (initial : α) : IO (Signal α) :=
  Signal.create initial (some ctx.triggerRender) (some ctx.batchScope)

/-- React-style `useState`: returns `(getter, setter)` backed by a reactive `Signal α`. -/
def useState {α : Type} (ctx : HookContext) (initial : α) : IO (IO α × (α → IO Unit)) := do
  let sig ← ctx.useSignal initial
  pure (sig.get, sig.set)

/-- Mutable reference cell that persists across renders without triggering re-renders. -/
def useRef {α : Type} (_ctx : HookContext) (initial : α) : IO (IO.Ref α) :=
  IO.mkRef initial

/-- Execute multiple `Signal.set` calls and trigger at most one coalesced re-render at the end. -/
def batch {α : Type} (ctx : HookContext) (action : IO α) : IO α :=
  ctx.batchScope.run action

/-- Run a one-time mount effect (React `useEffect(..., [])`). -/
def useMountEffect (ctx : HookContext) (effect : IO Unit) : IO Unit := do
  let idx ← ctx.cursor.get
  ctx.cursor.set (idx + 1)
  let ran ← ctx.effectsRan.get
  if idx < ran.size then
    if !ran[idx]! then
      ctx.effectsRan.set (ran.set! idx true)
      effect
  else
    ctx.effectsRan.set (ran.push true)
    effect

/-- Create a derived `Memo α` computed on demand. -/
def useMemo {α : Type} (_ctx : HookContext) (compute : IO α) : Memo α :=
  Memo.create compute

end HookContext

/-- Options for running a declarative FerroUI application in Lean 4. -/
structure AppOptions where
  appName : String := "FerroUI Lean 4"
  title : String := "FerroUI"
  width : Float := 400.0
  height : Float := 300.0
  windowKey : Int64 := 1
  capturePath : Option String := none
  captureDelayMs : Int64 := 250
  deriving Repr, Inhabited

/-- Read `FERROUI_SHOT_PATH` from environment if `options.capturePath` is not explicitly set. -/
def resolveCapturePath (opts : AppOptions) : IO (Option String) := do
  match opts.capturePath with
  | some p => pure (some p)
  | none => IO.getEnv "FERROUI_SHOT_PATH"

/-- Capture a shown window's rendered frame to a PNG file (`ferro_window_capture_png`). -/
def captureWindowPng (win : Handle) (path : String) : IO Unit := do
  Abi.check (← Abi.windowCapturePng win path)

namespace App

private def commitWindowContent (opts : AppOptions) (content : VNode) : IO (Array EventHandler) := do
  let winNode : VNode := VNode.element ClassIds.Window.toInt64 opts.windowKey
    #[.text Props.title.id opts.title,
      .number Props.width.id opts.width,
      .number Props.height.id opts.height]
    #[content]
  commitVNode 0 winNode

private def attachFrameDispatcher (handlersRef : IO.Ref (Array EventHandler)) : IO Unit := do
  Abi.check (← Abi.frameSetDispatcher fun tag sender arg => do
    let idx := tag.toInt.toNat - 1
    let hs ← handlersRef.get
    if idx < hs.size then
      let txt ← Abi.frameEventText
      let num ← Abi.frameEventF64
      hs[idx]! { sender, tag, arg, text := txt, number := num }
    pure 0)

private def scheduleCaptureIfRequested (opts : AppOptions) (shotPath : Option String) : IO Unit := do
  match shotPath with
  | some path =>
    let headless ← IO.getEnv "FERROUI_HEADLESS"
    if headless == some "1" then
      let win ← Abi.frameFind 0 opts.windowKey
      if win != 0 then
        captureWindowPng win path
        let _ ← Abi.close win
    else
      let _ ← Abi.timerStart opts.captureDelayMs fun _ => do
        let win ← Abi.frameFind 0 opts.windowKey
        if win != 0 then
          captureWindowPng win path
          let _ ← Abi.close win
        pure 1
      pure ()
  | none => pure ()

/-- Run a low-level Imperative/Handle application (`ferro_app_run`). -/
def run (onStart : IO Unit) (appName : String := "FerroUI Lean 4") : IO Unit := do
  Abi.checkLibrary
  let _ ← Abi.appSetName appName
  let st ← Abi.appRun do
    Abi.registerTypes
    onStart
    pure 0
  Abi.check st

/-- Run a pure-functional Elm/React-style declarative application (`State × (Msg → IO Unit) → VNode`)
    reconciled through zero-copy binary frames (`ferro_frame_commit_bytes`). -/
def runDeclarative {S Msg : Type}
    (opts : AppOptions)
    (initialState : S)
    (update : Msg → S → IO S)
    (view : S → (Msg → IO Unit) → VNode)
    (onMounted : (Msg → IO Unit) → (IO S) → IO Unit := fun _ _ => pure ()) : IO Unit := do
  Abi.checkLibrary
  let _ ← Abi.appSetName opts.appName
  let shotPath ← resolveCapturePath opts
  let stateRef ← IO.mkRef initialState
  let handlersRef ← IO.mkRef (#[] : Array EventHandler)
  let dispatchRef ← IO.mkRef (fun (_ : Msg) => pure () : Msg → IO Unit)

  let renderOnce : IO Unit := do
    let s ← stateRef.get
    let disp ← dispatchRef.get
    handlersRef.set (← commitWindowContent opts (view s disp))

  let dispatch : Msg → IO Unit := fun msg => do
    let cur ← stateRef.get
    let next ← update msg cur
    stateRef.set next
    renderOnce
  dispatchRef.set dispatch

  let st ← Abi.appRun do
    Abi.registerTypes
    attachFrameDispatcher handlersRef
    renderOnce
    onMounted dispatch stateRef.get
    scheduleCaptureIfRequested opts shotPath
    pure 0
  Abi.check st

/-- Run a Setup-Once Reactive Component (`HookContext → IO (IO VNode)`) matching Rust
    `ferroui_view`'s `#[component]` + `signal` / `use_signal`: hooks are allocated once at mount
    and every `Signal.set` / `Signal.update` automatically re-renders via zero-copy binary frames. -/
def runComponent
    (opts : AppOptions)
    (setup : HookContext → IO (IO VNode)) : IO Unit := do
  Abi.checkLibrary
  let _ ← Abi.appSetName opts.appName
  let shotPath ← resolveCapturePath opts
  let handlersRef ← IO.mkRef (#[] : Array EventHandler)
  let renderFnRef ← IO.mkRef (pure () : IO Unit)
  let hookCtx ← HookContext.create (do (← renderFnRef.get))

  let st ← Abi.appRun do
    Abi.registerTypes
    let viewFn ← setup hookCtx
    let renderOnce : IO Unit := do
      handlersRef.set (← commitWindowContent opts (← viewFn))
    renderFnRef.set renderOnce
    attachFrameDispatcher handlersRef
    renderOnce
    scheduleCaptureIfRequested opts shotPath
    pure 0
  Abi.check st

/-- Run a React-Hooks-style reactive component (`HookContext → IO VNode`) that automatically
    re-renders whenever any `useSignal` updates, reconciled via zero-copy binary frames. -/
def runReactive
    (opts : AppOptions)
    (component : HookContext → IO VNode) : IO Unit := do
  Abi.checkLibrary
  let _ ← Abi.appSetName opts.appName
  let shotPath ← resolveCapturePath opts
  let handlersRef ← IO.mkRef (#[] : Array EventHandler)
  let renderFnRef ← IO.mkRef (pure () : IO Unit)
  let hookCtx ← HookContext.create (do (← renderFnRef.get))

  let renderOnce : IO Unit := do
    hookCtx.resetCursor
    handlersRef.set (← commitWindowContent opts (← component hookCtx))
  renderFnRef.set renderOnce

  let st ← Abi.appRun do
    Abi.registerTypes
    attachFrameDispatcher handlersRef
    renderOnce
    scheduleCaptureIfRequested opts shotPath
    pure 0
  Abi.check st

end App

end FerroUI
