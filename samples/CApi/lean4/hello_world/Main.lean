import FerroUI

open FerroUI

/-- Hello World in Lean 4 using a trimmed `ferroui.json` selection, React-like `useSignal` hooks,
    and declarative `rsx!` syntax verified at compile time by the Lean 4 kernel. -/
def main : IO Unit := do
  App.runComponent
    { appName := "Hello World (Lean 4)"
      title := "Hello, FerroUI from Lean 4!"
      width := 340.0
      height := 160.0 }
    fun ctx => do
      let clicks ← ctx.useSignal (0 : Nat)
      pure do
        let n ← clicks.get
        let label := if n == 0 then "Click me" else s!"Clicked {n} times"
        pure <| rsx! {
          StackPanel { spacing: 12.0, margin: "20",
            TextBlock { text: "Hello from Lean 4 + FerroUI!", fontSize: 18.0 },
            Button { name: "ClickMe", content: label, onClick: (fun _ => clicks.update (· + 1)) }
          }
        }
