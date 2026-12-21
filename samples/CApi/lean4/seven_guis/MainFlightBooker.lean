import SevenGuis.FlightBooker

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.FlightBooker.run (some path)
  | _ => SevenGuis.FlightBooker.run none
