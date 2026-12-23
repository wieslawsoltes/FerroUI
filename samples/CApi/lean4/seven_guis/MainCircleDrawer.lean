import SevenGuis.CircleDrawer

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.CircleDrawer.run (some path)
  | _ => SevenGuis.CircleDrawer.run none
