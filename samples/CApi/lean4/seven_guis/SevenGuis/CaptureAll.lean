import SevenGuis

/-- Captures a single 7GUIs task screenshot: `capture_all <task> <output.png>`. -/
def main (args : List String) : IO Unit := do
  match args with
  | [task, outPath] =>
    match task with
    | "counter" => SevenGuis.Counter.run (some outPath)
    | "temperature" => SevenGuis.Temperature.run (some outPath)
    | "flight_booker" => SevenGuis.FlightBooker.run (some outPath)
    | "timer" => SevenGuis.Timer.run (some outPath)
    | "crud" => SevenGuis.Crud.run (some outPath)
    | "circle_drawer" => SevenGuis.CircleDrawer.run (some outPath)
    | "cells" => SevenGuis.Cells.run (some outPath)
    | other => throw (IO.userError s!"unknown 7GUIs task: {other}")
  | _ =>
    throw (IO.userError "usage: capture_all <counter|temperature|flight_booker|timer|crud|circle_drawer|cells> <out.png>")
