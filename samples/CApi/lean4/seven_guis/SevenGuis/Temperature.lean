import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 2: Temperature Converter (Rust-style `rsx!` + Exact Round-Trip Proof)

  Demonstrates:
  - Rust-style `rsx! { StackPanel { ... } }`
  - Bidirectional `TextChanged` frame events without echo loops
  - Proven `temp_exact_roundtrip` and `temp_invalid_celsius_preserves_fahrenheit`
-/

namespace SevenGuis.Temperature

inductive Msg where
  | celsiusChanged (txt : String)
  | fahrenheitChanged (txt : String)

def update (msg : Msg) (s : TempState) : IO TempState :=
  match msg with
  | .celsiusChanged txt => pure (s.setCelsius txt)
  | .fahrenheitChanged txt => pure (s.setFahrenheit txt)

def view (s : TempState) (dispatch : Msg → IO Unit) : VNode :=
  rsx! {
    StackPanel { orientation: .vertical, spacing: 10.0, margin: "16",
      TextBlock { text: "7GUIs #2 — Temperature Converter (Lean 4 rsx!)", fontSize: 13.0, foreground: "#4A5568" },
      StackPanel { orientation: .horizontal, verticalAlignment: .center, spacing: 8.0,
        TextBox { name: "Celsius", text: s.celsiusText, width: 95.0,
          onTextChanged: (fun e => dispatch (.celsiusChanged e.text)) },
        TextBlock { text: "°C  =", verticalAlignment: .center, fontSize: 14.0 },
        TextBox { name: "Fahrenheit", text: s.fahrenheitText, width: 95.0,
          onTextChanged: (fun e => dispatch (.fahrenheitChanged e.text)) },
        TextBlock { text: "°F", verticalAlignment: .center, fontSize: 14.0 }
      },
      TextBlock { text: "Proven: f5ToC (cToF5 c) = c  &  invalid input preserves peer", fontSize: 11.0, foreground: "#2E7D32" }
    }
  }

def run (capturePath : Option String := none) : IO Unit :=
  App.runDeclarative
    { appName := "7GUIs Temperature Converter (Lean 4)"
      title := "TempConv — Lean 4"
      width := 420.0
      height := 145.0
      capturePath }
    ({ celsiusText := "25", fahrenheitText := "77" } : TempState)
    update
    view

end SevenGuis.Temperature
