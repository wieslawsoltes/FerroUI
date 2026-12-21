import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 7: Cells (Verified Formula Spreadsheet + Cycle-Safe Total Evaluator)

  Demonstrates:
  - Formula bar + interactive spreadsheet table built declaratively with `rsx!`
  - Real-time formula evaluation (`=B1 * C1`, `=sum(D1:D3)`, `=avg(D1:D3)`, `min`, `max`, `prod`, `count`)
  - Total cycle-safe evaluation over `FerroUI.Verified.evalWithCycleGuard`
    (`cells_direct_cycle_terminates`)
-/

namespace SevenGuis.Cells

inductive Msg where
  | selectCell (c : CellCoord)
  | editText (txt : String)
  | commitEdit

def update (msg : Msg) (s : SheetState) : IO SheetState :=
  match msg with
  | .selectCell c => pure { s with selected := c, editBuffer := s.rawText c }
  | .editText txt => pure { s with editBuffer := txt }
  | .commitEdit => pure (s.setCell s.selected s.editBuffer)

private def renderRow (s : SheetState) (dispatch : Msg → IO Unit) (rowIdx : Nat) : VNode :=
  let cols : Array Nat := #[0, 1, 2, 3, 4]
  rsx! {
    StackPanel { key: Int64.ofNat (1000 + rowIdx), orientation: .horizontal, spacing: 2.0,
      Border { width: 34.0, height: 28.0, background: "#E2E8F0", borderBrush: "#CBD5E0", borderThickness: "1",
        TextBlock { text: toString rowIdx, horizontalAlignment: .center, verticalAlignment: .center, fontSize: 12.0 }
      },
      for colIdx in cols =>
        Button {
          key: Int64.ofNat (rowIdx * 10 + colIdx + 1),
          width: 92.0,
          height: 28.0,
          padding: "4,2",
          content: (s.evalCell ⟨colIdx, rowIdx⟩).display,
          background: (if s.selected == ⟨colIdx, rowIdx⟩ then "#DBEAFE"
                       else if rowIdx == 0 then "#F1F5F9"
                       else "#FFFFFF"),
          borderBrush: (if s.selected == ⟨colIdx, rowIdx⟩ then "#2563EB" else "#CBD5E0"),
          borderThickness: "1",
          onClick: (fun _ => dispatch (.selectCell ⟨colIdx, rowIdx⟩))
        }
    }
  }

def view (s : SheetState) (dispatch : Msg → IO Unit) : VNode :=
  let colHeaders : Array String := #["A", "B", "C", "D", "E"]
  let rowIndices : Array Nat := #[0, 1, 2, 3, 4, 5, 6]
  let rows : Array VNode := rowIndices.map (renderRow s dispatch)
  rsx! {
    StackPanel { orientation: .vertical, spacing: 8.0, margin: "14",
      TextBlock { text: "7GUIs #7 — Cells (Lean 4 Verified Total Formula Engine)", fontSize: 13.0, foreground: "#4A5568" },
      StackPanel { orientation: .horizontal, spacing: 8.0, verticalAlignment: .center,
        Border { width: 46.0, height: 30.0, background: "#E2E8F0", cornerRadius: "4",
          TextBlock { text: s.selected.label, horizontalAlignment: .center, verticalAlignment: .center, fontSize: 13.0 }
        },
        TextBox { name: "Formula", text: s.editBuffer, width: 340.0,
          onTextChanged: (fun e => dispatch (.editText e.text)) },
        Button { name: "Set", onClick: (fun _ => dispatch .commitEdit), "Apply" }
      },
      StackPanel { orientation: .vertical, spacing: 2.0,
        StackPanel { orientation: .horizontal, spacing: 2.0,
          Border { width: 34.0, height: 26.0, background: "#CBD5E0",
            TextBlock { text: "", horizontalAlignment: .center, verticalAlignment: .center }
          },
          for h in colHeaders =>
            Border { width: 92.0, height: 26.0, background: "#E2E8F0", borderBrush: "#CBD5E0", borderThickness: "1",
              TextBlock { text: h, horizontalAlignment: .center, verticalAlignment: .center, fontSize: 12.0 }
            }
        },
        { ... rows }
      },
      TextBlock { text: "Proven: cycle-safe total evaluation terminates on all formula graphs", fontSize: 11.0, foreground: "#2E7D32" }
    }
  }

def run (capturePath : Option String := none) : IO Unit :=
  App.runDeclarative
    { appName := "7GUIs Cells (Lean 4)"
      title := "Cells — Lean 4"
      width := 540.0
      height := 360.0
      capturePath }
    SheetState.example
    update
    view

end SevenGuis.Cells
