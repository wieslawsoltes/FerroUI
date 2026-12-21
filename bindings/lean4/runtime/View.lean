import FerroUI.Abi
import FerroUI.Ids
import FerroUI.Frame
import FerroUI.Signals
import FerroUI.Handles
import FerroUI.Builders

/-!
  # FerroUI Declarative React-Like View Runtime, Hooks, Custom Controls & Capture

  Provides:
  - **React-like Hooks** (`HookContext`, `useState`, `useSignal`, `useMemo`, `useEffect`, `useRef`)
    matching `samples/SevenGuis/Hooks/*`
  - **Declarative Elm/React App Loop** (`App.runDeclarative`, `App.runReactive`) backed by
    zero-copy `ferro_frame_commit_bytes` reconciliation
  - **Custom Controls & Vector Drawing** (`CustomControl`, `DrawContext`) over `ferro_class_*`
    and `ferro_draw_*`
  - **Window Screenshot Capture** (`captureWindowPng`, automatic `FERROUI_SHOT_PATH` support for
    both GPU desktop and `FERROUI_HEADLESS=1` CPU Skia!)
-/

namespace FerroUI

/-- Runtime hook storage enabling React-like `useState` / `useSignal` / `useEffect` / `useRef`
    inside Lean 4 functional components. -/
structure HookContext where
  triggerRender : IO Unit
  cursor : IO.Ref Nat
  slots : IO.Ref (Array (IO.Ref Unit))
  effectsRan : IO.Ref (Array Bool)

namespace HookContext

def create (triggerRender : IO Unit) : IO HookContext := do
  pure {
    triggerRender
    cursor := ← IO.mkRef 0
    slots := ← IO.mkRef #[]
    effectsRan := ← IO.mkRef #[]
  }

def resetCursor (ctx : HookContext) : IO Unit :=
  ctx.cursor.set 0

/-- Create a stateful reactive `Signal α` bound to this component's re-render loop. -/
def useSignal {α : Type} (ctx : HookContext) (initial : α) : IO (Signal α) :=
  Signal.create initial (some ctx.triggerRender)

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

/-- Custom control base classes (`ferro_class_register`). -/
inductive ControlBase where
  | control
  | panel
  | decorator
  | contentControl
  deriving BEq, DecidableEq, Repr, Inhabited

def ControlBase.toInt32 : ControlBase → Int32
  | .control => 1
  | .panel => 2
  | .decorator => 3
  | .contentControl => 4

/-- Pointer event kind passed to custom control pointer callbacks. -/
def pointerKindPressed : Int32 := 1
def pointerKindMoved : Int32 := 2
def pointerKindReleased : Int32 := 3

/-- Safe typed wrapper around a `ferro_draw_*` rendering context. -/
structure DrawContext where
  raw : Int64
  deriving BEq, Repr, Inhabited

namespace DrawContext

def brush (argb : Int64) : IO Int64 := Abi.drawBrush argb
def pen (argb : Int64) (thickness : Float) : IO Int64 := Abi.drawPen argb thickness

def rect (ctx : DrawContext) (x y w h : Float) (rx : Float := 0.0) (ry : Float := 0.0)
    (brush : Int64 := 0) (pen : Int64 := 0) : IO Unit := do
  Abi.check (← Abi.drawRect ctx.raw x y w h rx ry brush pen)

def ellipse (ctx : DrawContext) (x y w h : Float)
    (brush : Int64 := 0) (pen : Int64 := 0) : IO Unit := do
  Abi.check (← Abi.drawEllipse ctx.raw x y w h brush pen)

def line (ctx : DrawContext) (x1 y1 x2 y2 : Float) (pen : Int64) : IO Unit := do
  Abi.check (← Abi.drawLine ctx.raw x1 y1 x2 y2 pen)

def text (ctx : DrawContext) (content : String) (x y size : Float) (brush : Int64) : IO Unit := do
  Abi.check (← Abi.drawText ctx.raw content x y size brush)

def pushClip (ctx : DrawContext) (x y w h : Float) : IO Unit := do
  Abi.check (← Abi.drawPushClip ctx.raw x y w h)

def pushOpacity (ctx : DrawContext) (opacity : Float) : IO Unit := do
  Abi.check (← Abi.drawPushOpacity ctx.raw opacity)

def pop (ctx : DrawContext) : IO Unit := do
  Abi.check (← Abi.drawPop ctx.raw)

end DrawContext

/-- Definition of a custom FerroUI control implemented directly in Lean 4! -/
structure CustomControlSpec where
  name : String
  base : ControlBase := .control
  measure : Handle → Float → Float → IO (Float × Float) := fun _ aw ah => pure (aw, ah)
  arrange : Handle → Float → Float → IO (Float × Float) := fun _ fw fh => pure (fw, fh)
  render : Handle → DrawContext → IO Unit := fun _ _ => pure ()
  onPointer : Handle → Int32 → Float → Float → Int64 → IO Bool := fun _ _ _ _ _ => pure false

/-- Register a Lean-implemented custom control class and return its runtime `typeId`. -/
def registerCustomControl (spec : CustomControlSpec) : IO Int64 := do
  let classId ← Abi.classRegister spec.name spec.base.toInt32
  if classId < 0 then throw (← Abi.lastError)
  let st ← Abi.classSetCallbacks classId
    spec.measure
    spec.arrange
    (fun h ctx => do
      spec.render h ⟨ctx⟩
      pure 0)
    (fun h kind x y mods => do
      let handled ← spec.onPointer h kind x y mods
      pure (if handled then 1 else 0))
  Abi.check st
  pure classId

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
    reconciled through zero-copy binary frames (`ferro_frame_commit_bytes`).
    Supports `onMounted` hook (for timers, scripted scenarios, or extra setup) and automatic
    screenshot capture via `AppOptions.capturePath` or `FERROUI_SHOT_PATH`. -/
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
    let content := view s disp
    let winNode : VNode := VNode.element ClassIds.Window.toInt64 opts.windowKey
      #[.text Props.title.id opts.title,
        .number Props.width.id opts.width,
        .number Props.height.id opts.height]
      #[content]
    let handlers ← commitVNode 0 winNode
    handlersRef.set handlers

  let dispatch : Msg → IO Unit := fun msg => do
    let cur ← stateRef.get
    let next ← update msg cur
    stateRef.set next
    renderOnce
  dispatchRef.set dispatch

  let st ← Abi.appRun do
    Abi.registerTypes
    Abi.check (← Abi.frameSetDispatcher fun tag sender arg => do
      let idx := tag.toInt.toNat - 1
      let hs ← handlersRef.get
      if idx < hs.size then
        let txt ← Abi.frameEventText
        let num ← Abi.frameEventF64
        hs[idx]! { sender, tag, arg, text := txt, number := num }
      pure 0)
    renderOnce
    onMounted dispatch stateRef.get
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
      let content ← viewFn
      let winNode : VNode := VNode.element ClassIds.Window.toInt64 opts.windowKey
        #[.text Props.title.id opts.title,
          .number Props.width.id opts.width,
          .number Props.height.id opts.height]
        #[content]
      let handlers ← commitVNode 0 winNode
      handlersRef.set handlers
    renderFnRef.set renderOnce
    Abi.check (← Abi.frameSetDispatcher fun tag sender arg => do
      let idx := tag.toInt.toNat - 1
      let hs ← handlersRef.get
      if idx < hs.size then
        let txt ← Abi.frameEventText
        let num ← Abi.frameEventF64
        hs[idx]! { sender, tag, arg, text := txt, number := num }
      pure 0)
    renderOnce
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
    let content ← component hookCtx
    let winNode : VNode := VNode.element ClassIds.Window.toInt64 opts.windowKey
      #[.text Props.title.id opts.title,
        .number Props.width.id opts.width,
        .number Props.height.id opts.height]
      #[content]
    let handlers ← commitVNode 0 winNode
    handlersRef.set handlers
  renderFnRef.set renderOnce

  let st ← Abi.appRun do
    Abi.registerTypes
    Abi.check (← Abi.frameSetDispatcher fun tag sender arg => do
      let idx := tag.toInt.toNat - 1
      let hs ← handlersRef.get
      if idx < hs.size then
        let txt ← Abi.frameEventText
        let num ← Abi.frameEventF64
        hs[idx]! { sender, tag, arg, text := txt, number := num }
      pure 0)
    renderOnce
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
    pure 0
  Abi.check st

end App

end FerroUI
