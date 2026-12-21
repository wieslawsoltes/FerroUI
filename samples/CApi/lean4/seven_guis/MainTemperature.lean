import SevenGuis.Temperature

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.Temperature.run (some path)
  | _ => SevenGuis.Temperature.run none
