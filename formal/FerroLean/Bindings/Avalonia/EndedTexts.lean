/-!
  # FerroLean.Bindings.Avalonia.EndedTexts

  A list of texts crosses the boundary as one text, with a zero after each of them: the arguments of an application
  (`members_lifetime.rs`) and the classes of a notification (`members_given.rs`). The other side has the texts that were given, however
  many there are: none and one empty text are not the same, which they are with a mark between the texts alone.
-/

namespace FerroLean.Bindings.Avalonia.EndedTexts

/-- The character after a text. No text has it. -/
def zero : Nat := 0

/-- `ended`: the texts, a zero after each. -/
def ended : List (List Nat) → List Nat
  | [] => []
  | text :: rest => text ++ zero :: ended rest

/-- `split_terminator`: what comes before each zero, and what comes after the last one where something does. -/
def split : List Nat → List (List Nat)
  | [] => []
  | c :: rest =>
    if c = zero then [] :: split rest
    else match split rest with
      | [] => [[c]]
      | text :: more => (c :: text) :: more

theorem split_of_first (text rest : List Nat) (plain : zero ∉ text) : split (text ++ zero :: rest) = text :: split rest := by
  induction text with
  | nil => simp [split]
  | cons c more ih =>
    simp only [List.mem_cons, not_or] at plain
    simp [split, Ne.symm plain.1, ih plain.2]

/-- The other side has the texts that were given, however many there are. -/
theorem all_texts_come (texts : List (List Nat)) (plain : ∀ text ∈ texts, zero ∉ text) : split (ended texts) = texts := by
  induction texts with
  | nil => rfl
  | cons text rest ih =>
    show split (text ++ zero :: ended rest) = text :: rest
    rw [split_of_first text _ (plain text List.mem_cons_self), ih (fun t m => plain t (List.mem_cons_of_mem _ m))]

/-- The texts with a zero between them alone. -/
def between : List (List Nat) → List Nat
  | [] => []
  | [text] => text
  | text :: next :: rest => text ++ zero :: between (next :: rest)

/-- Counterexample: with a zero between them alone an application without arguments is one with an empty argument. -/
theorem between_them_none_is_one_empty_text : between [] = between [[]] ∧ ended [] ≠ ended [[]] := by decide

end FerroLean.Bindings.Avalonia.EndedTexts
