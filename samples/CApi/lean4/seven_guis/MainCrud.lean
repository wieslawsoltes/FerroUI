import SevenGuis.Crud

def main (args : List String) : IO Unit :=
  match args with
  | ["--capture", path] => SevenGuis.Crud.run (some path)
  | _ => SevenGuis.Crud.run none
