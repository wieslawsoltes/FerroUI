import FerroUI
import SevenGuis.VerifiedModels

open FerroUI

/-!
  # 7GUIs Task 3: Flight Booker (Dependent Proof-Carrying `BookingReceipt`)

  Demonstrates Lean 4's dependent types directly in a live GUI:
  `bookVerified` REQUIRES a kernel proof witness `h : s.ValidBooking`.
  Invalid dates highlight in coral (`#FFC8C8`), and a return flight with return date < start date
  is mathematically prevented from ever producing a `BookingReceipt`!
-/

namespace SevenGuis.FlightBooker

inductive Msg where
  | toggleKind
  | setStart (txt : String)
  | setReturn (txt : String)
  | book

def update (msg : Msg) (s : FlightState) : IO FlightState :=
  match msg with
  | .toggleKind =>
    let nextKind := match s.kind with | .oneWay => .returnFlight | .returnFlight => .oneWay
    pure { s with kind := nextKind, message := "" }
  | .setStart txt => pure { s with startText := txt }
  | .setReturn txt => pure { s with returnText := txt }
  | .book =>
    -- Dependent proof gate: constructs `BookingReceipt s` ONLY with a verified proof `h : s.ValidBooking`!
    if h : s.ValidBooking then
      let receipt : BookingReceipt s := bookVerified s h
      pure { s with message := receipt.summary }
    else
      pure s

def view (s : FlightState) (dispatch : Msg → IO Unit) : VNode :=
  let startValid := s.startDate.isSome
  let returnValid := s.returnDate.isSome
  let isReturn := s.kind == .returnFlight
  let canBook := s.canBookBool
  rsx! {
    StackPanel { orientation: .vertical, spacing: 8.0, margin: "16", width: 410.0,
      TextBlock { text: "7GUIs #3 — Flight Booker (Dependent Proofs)", fontSize: 13.0, foreground: "#4A5568" },
      Button { name: "Kind", content: s!"Mode: {s.kind.label}  (click to switch)",
        horizontalAlignment: .stretch,
        onClick: (fun _ => dispatch .toggleKind) },
      TextBox { name: "Start", text: s.startText,
        background: (if startValid then "White" else "#FFC8C8"),
        onTextChanged: (fun e => dispatch (.setStart e.text)) },
      TextBox { name: "Return", text: s.returnText,
        isEnabled: isReturn,
        background: (if returnValid || !isReturn then "White" else "#FFC8C8"),
        onTextChanged: (fun e => dispatch (.setReturn e.text)) },
      Button { name: "Book", isEnabled: canBook, horizontalAlignment: .stretch,
        onClick: (fun _ => dispatch .book), "Book" },
      TextBlock { name: "Message", text: s.message, fontSize: 12.0, foreground: "#1E40AF" },
      TextBlock { text: "Proven: BookingReceipt requires h : s.ValidBooking", fontSize: 11.0, foreground: "#2E7D32" }
    }
  }

def initialSample : FlightState :=
  let base : FlightState := {
    kind := .returnFlight
    startText := "27.03.2026"
    returnText := "03.04.2026"
  }
  if h : base.ValidBooking then
    { base with message := (bookVerified base h).summary }
  else base

def run (capturePath : Option String := none) : IO Unit :=
  App.runDeclarative
    { appName := "7GUIs Flight Booker (Lean 4)"
      title := "Flight Booker — Lean 4"
      width := 445.0
      height := 295.0
      capturePath }
    initialSample
    update
    view

end SevenGuis.FlightBooker
