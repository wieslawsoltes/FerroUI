import FerroUI.Abi.Types
import FerroUI.Abi.Core
import FerroUI.Abi.Controls

/-!
  # FerroUI Custom Controls & Vector Drawing Context

  Modularized separately from `FerroUI.View` so minimal selections that omit the
  `controls` ABI group never compile or link custom-control / drawing code.
-/

namespace FerroUI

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

end FerroUI
