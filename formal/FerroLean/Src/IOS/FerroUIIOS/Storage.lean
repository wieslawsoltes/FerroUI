/-!
  # FerroLean.Src.IOS.FerroUIIOS.Storage
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Storage

def combinePath (folder name : List Char) : List Char :=
  match name with
  | [] => folder
  | c :: rest =>
    if c = '/' then c :: rest
    else match folder with
    | [] => c :: rest
    | _ => if folder.getLast? = some '/' then folder ++ (c :: rest) else folder ++ ('/' :: c :: rest)

theorem ios_storage_combine_identities_and_rooted_override (f n : List Char) :
    combinePath f [] = f ∧
    combinePath [] n = n ∧
    combinePath ['/','a'] ['/','b'] = ['/','b'] ∧
    combinePath ['/','a','/'] ['c'] = ['/','a','/','c'] ∧
    combinePath ['/','a'] ['c'] = ['/','a','/','c'] := by
  refine ⟨rfl, ?_, rfl, rfl, rfl⟩
  cases n with
  | nil => rfl
  | cons c tl =>
    unfold combinePath
    by_cases h : c = '/' <;> simp [h]

end FerroLean.Src.IOS.FerroUIIOS.Storage
