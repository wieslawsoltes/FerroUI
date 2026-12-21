import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 1: Counter (React-like Hooks + JSX `ui!` Syntax)

  Demonstrates:
  - JSX/React-style `ui! { <StackPanel ...> ... </StackPanel> }`
  - `App.runComponent` + `ctx.useSignal` reactive hook
  - Kernel-proven `CounterState.increment` (`counter_increment_strict_monotone`)
-/

namespace SevenGuis.Counter

def view (state : CounterState) (onInc : EventHandler) : VNode :=
  ui! {
    <StackPanel orientation={.vertical} spacing={10.0} margin="16">
      <TextBlock text="7GUIs #1 — Counter (Lean 4 JSX ui! + Hooks)" fontSize={13.0} foreground="#4A5568" />
      <StackPanel orientation={.horizontal} verticalAlignment={.center} spacing={10.0}>
        <TextBox name="Count" text={toString state.count} isReadOnly={true} width={110.0} />
        <Button name="Increment" onClick={onInc}>"Count"</Button>
      </StackPanel>
      <TextBlock text="Proven: ∀ n, n < (increment n).count" fontSize={11.0} foreground="#2E7D32" />
    </StackPanel>
  }

def run (capturePath : Option String := none) (initialCount : Nat := 7) : IO Unit :=
  App.runComponent
    { appName := "7GUIs Counter (Lean 4)"
      title := "Counter — Lean 4"
      width := 340.0
      height := 145.0
      capturePath }
    fun ctx => do
      let stateSig ← ctx.useSignal ({ count := initialCount } : CounterState)
      pure do
        let st ← stateSig.get
        pure <| view st (fun _ => stateSig.update CounterState.increment)

end SevenGuis.Counter
