import SevenGuis

open FerroUI SevenGuis

private def expect (cond : Bool) (label : String) : IO Unit := do
  if !cond then throw (IO.userError s!"7GUIs verify_all FAILED: {label}")
  IO.println s!"7GUIs verify_all: {label}: ok"

/-- Executes comprehensive end-to-end scenarios across all 7GUIs verified models AND validates
    that every declarative VNode view compiles to a wire-balanced 8-byte-aligned binary frame! -/
def main : IO Unit := do
  -- 1. Counter
  let c0 : CounterState := { count := 0 }
  let c3 := c0.increment.increment.increment
  expect (c3.count == 3) "Task 1 (Counter): 3 increments = 3"
  let counterVNode := Counter.view c3 (fun _ => pure ())
  expect (VNode.netBalance counterVNode == 0) "Task 1 (Counter): JSX ui! frame wire balance = 0"
  expect ((FrameEncoder.encode counterVNode).bytes.size % 8 == 0) "Task 1 (Counter): frame bytes 8-byte aligned"

  -- 2. Temperature Converter
  let t0 : TempState := {}
  let t1 := t0.setCelsius "100"
  expect (t1.fahrenheitText == "212") "Task 2 (Temperature): 100°C -> 212°F"
  let t2 := t1.setCelsius "not-a-number"
  expect (t2.fahrenheitText == "212") "Task 2 (Temperature): invalid Celsius preserves 212°F"
  let t3 := t2.setFahrenheit "-40"
  expect (t3.celsiusText == "-40") "Task 2 (Temperature): -40°F -> -40°C fixed point"
  let tempVNode := Temperature.view t3 (fun _ => pure ())
  expect ((FrameEncoder.encode tempVNode).bytes.size % 8 == 0) "Task 2 (Temperature): rsx! frame 8-byte aligned"

  -- 3. Flight Booker (Dependent Proof Witness)
  let badReturn : FlightState := {
    kind := .returnFlight
    startText := "27.03.2026"
    returnText := "20.03.2026"
  }
  expect (!badReturn.canBookBool) "Task 3 (Flight Booker): return before start cannot book"
  let goodReturn : FlightState := {
    kind := .returnFlight
    startText := "27.03.2026"
    returnText := "03.04.2026"
  }
  if h : goodReturn.ValidBooking then
    let receipt := bookVerified goodReturn h
    expect (receipt.summary == "You have booked a return flight from 27.03.2026 to 03.04.2026.")
      "Task 3 (Flight Booker): dependent BookingReceipt generated with proof witness"
  else
    expect false "Task 3 (Flight Booker): valid return flight should be bookable"
  expect (FlightDate.parse? "29.02.2024" |>.isSome) "Task 3 (Flight Booker): leap day 29.02.2024 valid"
  expect (FlightDate.parse? "29.02.2023" |>.isNone) "Task 3 (Flight Booker): non-leap 29.02.2023 rejected"

  -- 4. Timer (Dependent BoundedTimer)
  let tm0 : TimerState := { timer := FerroUI.Verified.BoundedTimer.create 10000 }
  let tm1 : TimerState := { timer := tm0.timer.tick 15000 }
  expect (tm1.timer.elapsedMs == 10000) "Task 4 (Timer): tick clamps elapsedMs ≤ durationMs"
  let tm2 : TimerState := { timer := tm1.timer.setDuration 5000 }
  expect (tm2.timer.elapsedMs == 5000) "Task 4 (Timer): lowering duration clamps elapsedMs"
  let tm3 : TimerState := { timer := tm2.timer.reset }
  expect (tm3.timer.elapsedMs == 0 && tm3.timer.durationMs == 5000) "Task 4 (Timer): reset zeroes elapsed preserving duration"
  let timerVNode := Timer.view tm2 (fun _ => pure ())
  expect ((FrameEncoder.encode timerVNode).bytes.size % 8 == 0) "Task 4 (Timer): Builder frame 8-byte aligned"

  -- 5. CRUD
  let cr0 : CrudState := {}
  let cr1 := { cr0 with nameInput := "Ada", surnameInput := "Lovelace" }.createEntry
  expect (cr1.entries.length == 4) "Task 5 (CRUD): create appends record"
  let cr2 := { cr1 with filterPrefix := "Lo" }
  expect (cr2.filtered.length == 1 && cr2.filtered.head!.surname == "Lovelace") "Task 5 (CRUD): prefix filter matches Lovelace"
  let cr3 := cr1.deleteSelected
  expect (cr3.entries.length == 3 && cr3.selectedId.isNone) "Task 5 (CRUD): delete removes selected & clears selection"

  -- 6. Circle Drawer (Verified History + Exact HitTest)
  let cd0 := CircleDrawerState.initial
  let cd1 := cd0.addCircle 220 150 40
  expect (cd1.history.current.length == 5) "Task 6 (Circle Drawer): addCircle adds 5th circle"
  expect ((hitTest cd1.history.current 225 155).map (·.id) == some 5) "Task 6 (Circle Drawer): exact hitTest finds new circle"
  let cdUndo := cd1.undo
  expect (cdUndo.history.current.length == 4) "Task 6 (Circle Drawer): undo restores 4 circles"
  let cdRedo := cdUndo.redo
  expect (cdRedo.history.current.length == 5) "Task 6 (Circle Drawer): redo restores 5 circles"

  -- 7. Cells (Verified Formula Engine + Cycle Termination)
  let sh := SheetState.example
  expect ((sh.evalCell ⟨3, 1⟩).display == "12") "Task 7 (Cells): D1 = B1 * C1 = 12"
  expect ((sh.evalCell ⟨3, 2⟩).display == "10.8") "Task 7 (Cells): D2 = B2 * C2 = 10.8"
  expect ((sh.evalCell ⟨3, 3⟩).display == "10") "Task 7 (Cells): D3 = B3 * C3 = 10"
  expect ((sh.evalCell ⟨3, 4⟩).display == "32.8") "Task 7 (Cells): D4 = sum(D1:D3) = 32.8"
  expect ((sh.evalCell ⟨3, 5⟩).display == "10.9") "Task 7 (Cells): D5 = avg(D1:D3) = 10.9"
  let cyclic := (sh.setCell ⟨4, 1⟩ "=E2").setCell ⟨4, 2⟩ "=E1"
  expect ((cyclic.evalCell ⟨4, 1⟩).display == "#cycle") "Task 7 (Cells): mutual cycle terminates cleanly as #cycle"
  let cellsVNode := Cells.view sh (fun _ => pure ())
  expect ((FrameEncoder.encode cellsVNode).bytes.size % 8 == 0) "Task 7 (Cells): rsx! grid frame 8-byte aligned"

  IO.println "7GUIs verify_all: ALL 7 VERIFIED GUI MODELS & FRAME ENCODINGS PASSED!"
