import SevenGuis.Timer

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.Timer.run (some path)
  | _ => SevenGuis.Timer.run none
