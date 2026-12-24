import SevenGuis.Cells

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.Cells.run (some path)
  | _ => SevenGuis.Cells.run none
