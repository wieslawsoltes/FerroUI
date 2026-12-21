import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 5: CRUD (Rust-style `rsx!` with `for` List Rendering + Verified Prefix Filter)

  Demonstrates:
  - Dynamic `for person in filtered => ...` list rendering inside `rsx!`
  - Verified `crud_filter_sound_and_complete` & `crud_update_preserves_length`
-/

namespace SevenGuis.Crud

inductive Msg where
  | setFilter (txt : String)
  | setName (txt : String)
  | setSurname (txt : String)
  | select (p : Person)
  | create
  | update
  | delete

def update (msg : Msg) (s : CrudState) : IO CrudState :=
  match msg with
  | .setFilter txt => pure { s with filterPrefix := txt }
  | .setName txt => pure { s with nameInput := txt }
  | .setSurname txt => pure { s with surnameInput := txt }
  | .select p => pure { s with selectedId := some p.id, nameInput := p.name, surnameInput := p.surname }
  | .create => pure s.createEntry
  | .update => pure s.updateSelected
  | .delete => pure s.deleteSelected

def view (s : CrudState) (dispatch : Msg → IO Unit) : VNode :=
  let shown := s.filtered.toArray
  let hasSelection := s.selectedId.isSome
  rsx! {
    StackPanel { orientation: .vertical, spacing: 10.0, margin: "16",
      TextBlock { text: "7GUIs #5 — CRUD (Lean 4 rsx! + Verified Prefix Filter)", fontSize: 13.0, foreground: "#4A5568" },
      StackPanel { orientation: .horizontal, spacing: 8.0,
        TextBlock { text: "Filter prefix:", verticalAlignment: .center, width: 95.0 },
        TextBox { name: "Prefix", text: s.filterPrefix, width: 150.0,
          onTextChanged: (fun e => dispatch (.setFilter e.text)) }
      },
      StackPanel { orientation: .horizontal, spacing: 14.0,
        Border { borderBrush: "#CBD5E0", borderThickness: "1", cornerRadius: "4",
          width: 210.0, height: 150.0, padding: "4", background: "#F8FAFC",
          StackPanel { orientation: .vertical, spacing: 4.0,
            for p in shown =>
              Button { key: Int64.ofNat p.id, content: p.display,
                horizontalAlignment: .stretch,
                background: (if s.selectedId == some p.id then "#DBEAFE" else "Transparent"),
                onClick: (fun _ => dispatch (.select p)) }
          }
        },
        StackPanel { orientation: .vertical, spacing: 8.0, width: 190.0,
          StackPanel { orientation: .horizontal, spacing: 6.0,
            TextBlock { text: "Name:", width: 68.0, verticalAlignment: .center },
            TextBox { name: "Name", text: s.nameInput, width: 115.0,
              onTextChanged: (fun e => dispatch (.setName e.text)) }
          },
          StackPanel { orientation: .horizontal, spacing: 6.0,
            TextBlock { text: "Surname:", width: 68.0, verticalAlignment: .center },
            TextBox { name: "Surname", text: s.surnameInput, width: 115.0,
              onTextChanged: (fun e => dispatch (.setSurname e.text)) }
          }
        }
      },
      StackPanel { orientation: .horizontal, spacing: 8.0,
        Button { name: "Create", onClick: (fun _ => dispatch .create), "Create" },
        Button { name: "Update", isEnabled: hasSelection, onClick: (fun _ => dispatch .update), "Update" },
        Button { name: "Delete", isEnabled: hasSelection, onClick: (fun _ => dispatch .delete), "Delete" }
      },
      TextBlock { text: "Proven: p ∈ filtered ↔ p ∈ entries ∧ p.matchesPrefix prefix", fontSize: 11.0, foreground: "#2E7D32" }
    }
  }

def run (capturePath : Option String := none) : IO Unit :=
  App.runDeclarative
    { appName := "7GUIs CRUD (Lean 4)"
      title := "CRUD — Lean 4"
      width := 465.0
      height := 315.0
      capturePath }
    ({} : CrudState)
    update
    view

end SevenGuis.Crud
