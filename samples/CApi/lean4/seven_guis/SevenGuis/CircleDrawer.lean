import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 6: Circle Drawer (`Canvas` + `Ellipse` + Verified Undo/Redo `History`)

  Demonstrates:
  - Interactive `Canvas` with positioned `Ellipse` circles (`canvasLeft`, `canvasTop`)
  - Pointer hit-testing via verified `hitTest` (`hitTest_contains_point`)
  - Exact algebraic Undo/Redo backed by `FerroUI.Verified.History` (`circle_add_undo_redo_exact`)
  - Live diameter adjustment slider for the selected circle
-/

namespace SevenGuis.CircleDrawer

inductive Msg where
  | canvasClick (x y : Float)
  | setDiameter (d : Nat)
  | commitDiameter
  | undo
  | redo

def update (msg : Msg) (s : CircleDrawerState) : IO CircleDrawerState :=
  match msg with
  | .canvasClick x y =>
    let px : Int := x.toUInt64.toNat
    let py : Int := y.toUInt64.toNat
    match hitTest s.history.current px py with
    | some hit => pure { s with selectedId := some hit.id, adjustingDiameter := hit.diameter }
    | none => pure (s.addCircle px py 36)
  | .setDiameter d =>
    pure { s with adjustingDiameter := max 4 d }
  | .commitDiameter =>
    match s.selectedId with
    | some cid => pure (s.commitDiameter cid s.adjustingDiameter)
    | none => pure s
  | .undo => pure s.undo
  | .redo => pure s.redo

def view (s : CircleDrawerState) (dispatch : Msg → IO Unit) : VNode :=
  let circles := s.history.current.toArray
  let canUndo := s.history.canUndo
  let canRedo := s.history.canRedo
  let selectedLabel := match s.selectedId with
    | some cid => s!"Adjust diameter of circle #{cid}: {s.adjustingDiameter}px"
    | none => "Click canvas to add a circle, or click a circle to select it"
  rsx! {
    StackPanel { orientation: .vertical, spacing: 10.0, margin: "16",
      TextBlock { text: "7GUIs #6 — Circle Drawer (Verified Undo/Redo + HitTest)", fontSize: 13.0, foreground: "#4A5568" },
      StackPanel { orientation: .horizontal, horizontalAlignment: .center, spacing: 10.0,
        Button { name: "Undo", isEnabled: canUndo, onClick: (fun _ => dispatch .undo), "Undo" },
        Button { name: "Redo", isEnabled: canRedo, onClick: (fun _ => dispatch .redo), "Redo" }
      },
      Border { borderBrush: "#94A3B8", borderThickness: "1", cornerRadius: "4",
        background: "#FFFFFF", width: 420.0, height: 220.0,
        Canvas { name: "Canvas", width: 418.0, height: 218.0, background: "#F8FAFC",
          onPointerPressed: (fun e => do
            let x ← Abi.eventX e.sender
            let y ← Abi.eventY e.sender
            dispatch (.canvasClick x y)),
          for c in circles =>
            Ellipse {
              key: Int64.ofNat c.id,
              width: (if s.selectedId == some c.id then s.adjustingDiameter.toFloat else c.diameter.toFloat),
              height: (if s.selectedId == some c.id then s.adjustingDiameter.toFloat else c.diameter.toFloat),
              canvasLeft: (c.x.toFloat - (if s.selectedId == some c.id then s.adjustingDiameter.toFloat else c.diameter.toFloat) / 2.0),
              canvasTop: (c.y.toFloat - (if s.selectedId == some c.id then s.adjustingDiameter.toFloat else c.diameter.toFloat) / 2.0),
              fill: (if s.selectedId == some c.id then "#93C5FD" else "#E2E8F0"),
              stroke: (if s.selectedId == some c.id then "#1D4ED8" else "#334155"),
              strokeThickness: 2.0
            }
        }
      },
      StackPanel { orientation: .horizontal, spacing: 10.0, verticalAlignment: .center,
        TextBlock { text: selectedLabel, fontSize: 12.0, width: 225.0, verticalAlignment: .center },
        Slider { name: "Diameter", minimum: 10.0, maximum: 100.0,
          value: s.adjustingDiameter.toFloat, width: 125.0,
          onValueChanged: (fun e => dispatch (.setDiameter e.number.toUInt64.toNat)) },
        Button { name: "Apply", isEnabled: s.selectedId.isSome,
          onClick: (fun _ => dispatch .commitDiameter), "Apply" }
      },
      TextBlock { text: "Proven: redo (undo (push h x)) = push h x  &  hitTest sound", fontSize: 11.0, foreground: "#2E7D32" }
    }
  }

def run (capturePath : Option String := none) : IO Unit :=
  App.runDeclarative
    { appName := "7GUIs Circle Drawer (Lean 4)"
      title := "Circle Drawer — Lean 4"
      width := 475.0
      height := 410.0
      capturePath }
    CircleDrawerState.initial
    update
    view

end SevenGuis.CircleDrawer
