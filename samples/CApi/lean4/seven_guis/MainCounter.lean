import SevenGuis.Counter

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.Counter.run (some path)
  | _ => SevenGuis.Counter.run none
