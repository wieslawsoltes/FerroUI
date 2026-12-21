import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 4: Timer (Fluent `Builder` API + Dependent `BoundedTimer`)

  Demonstrates:
  - Fluent `Builder` API (`StackPanel.build |>.spacing 10.0 ...`) matching Rust `samples/SevenGuis/Builders/Timer`
  - `FerroUI.Verified.BoundedTimer` carrying the dependent proof `elapsedMs ≤ durationMs`
  - Live `Abi.timerStart` ticking at 100 ms intervals
-/

namespace SevenGuis.Timer

inductive Msg where
  | tick (deltaMs : Nat)
  | setDurationMs (ms : Nat)
  | reset

def update (msg : Msg) (s : TimerState) : IO TimerState :=
  match msg with
  | .tick d => pure { timer := s.timer.tick d }
  | .setDurationMs ms => pure { timer := s.timer.setDuration ms }
  | .reset => pure { timer := s.timer.reset }

def view (s : TimerState) (dispatch : Msg → IO Unit) : VNode :=
  let pct := s.progressFraction * 100.0
  let durSec := s.timer.durationMs.toFloat / 1000.0
  StackPanel.build
    |>.orientation .vertical
    |>.spacing 10.0
    |>.margin "16"
    |>.width 365.0
    |>.child (TextBlock.build
      |>.text "7GUIs #4 — Timer (Lean 4 Builders + BoundedTimer)"
      |>.fontSize 13.0
      |>.foreground "#4A5568"
      |>.toVNode)
    |>.child (StackPanel.build
      |>.orientation .horizontal
      |>.spacing 10.0
      |>.child (TextBlock.build |>.text "Elapsed Time:" |>.width 100.0 |>.verticalAlignment .center |>.toVNode)
      |>.child (ProgressBar.build |>.name "Gauge" |>.minimum 0.0 |>.maximum 100.0 |>.value pct |>.width 200.0 |>.height 20.0 |>.toVNode)
      |>.toVNode)
    |>.child (TextBlock.build
      |>.name "Elapsed"
      |>.text s!"{s.elapsedLabel} / {s.durationLabel}"
      |>.fontSize 14.0
      |>.toVNode)
    |>.child (StackPanel.build
      |>.orientation .horizontal
      |>.spacing 10.0
      |>.child (TextBlock.build |>.text "Duration:" |>.width 100.0 |>.verticalAlignment .center |>.toVNode)
      |>.child (Slider.build
        |>.name "Duration"
        |>.minimum 1.0
        |>.maximum 30.0
        |>.value durSec
        |>.width 200.0
        |>.onValueChanged (fun e => dispatch (.setDurationMs ((e.number * 1000.0).toUInt64.toNat)))
        |>.toVNode)
      |>.toVNode)
    |>.child (Button.build
      |>.name "Reset"
      |>.content "Reset"
      |>.horizontalAlignment .stretch
      |>.onClick (fun _ => dispatch .reset)
      |>.toVNode)
    |>.child (TextBlock.build
      |>.text "Proven invariant in state type: elapsedMs ≤ durationMs"
      |>.fontSize 11.0
      |>.foreground "#2E7D32"
      |>.toVNode)
    |>.toVNode

def run (capturePath : Option String := none) : IO Unit :=
  let init : TimerState := { timer := (FerroUI.Verified.BoundedTimer.create 15000).tick 6400 }
  App.runDeclarative
    { appName := "7GUIs Timer (Lean 4)"
      title := "Timer — Lean 4"
      width := 405.0
      height := 240.0
      capturePath }
    init
    update
    view
    (onMounted := fun dispatch _ => do
      let _ ← Abi.timerStart 100 fun _ => do
        dispatch (.tick 100)
        pure 0
      pure ())

end SevenGuis.Timer
