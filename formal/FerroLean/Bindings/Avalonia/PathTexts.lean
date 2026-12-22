/-!
  # FerroLean.Bindings.Avalonia.PathTexts

  FerroUI reads the path of a binding (`ferro_avalonia_path`) and gives .NET one text, which has the kinds of the nodes
  and what belongs to each, with a character between them that no path has. .NET makes the nodes from those texts.
-/

namespace FerroLean.Bindings.Avalonia.PathTexts

/-- The character between the texts (`NEXT`). A path that has it is refused. -/
def mark : Nat := 0x1f

def join : List (List Nat) → List Nat
  | [] => []
  | [text] => text
  | text :: next :: rest => text ++ mark :: join (next :: rest)

/-- What .NET does with them: `string.Split`. -/
def split : List Nat → List (List Nat)
  | [] => [[]]
  | c :: rest =>
    if c = mark then [] :: split rest
    else match split rest with
      | [] => [[c]]
      | text :: more => (c :: text) :: more

theorem split_of_one (text : List Nat) (plain : mark ∉ text) : split text = [text] := by
  induction text with
  | nil => rfl
  | cons c rest ih =>
    simp only [List.mem_cons, not_or] at plain
    simp [split, Ne.symm plain.1, ih plain.2]

theorem split_of_first (text rest : List Nat) (plain : mark ∉ text) : split (text ++ mark :: rest) = text :: split rest := by
  induction text with
  | nil => simp [split]
  | cons c more ih =>
    simp only [List.mem_cons, not_or] at plain
    simp [split, Ne.symm plain.1, ih plain.2]

/-- .NET has the texts FerroUI gave. -/
theorem texts_come_as_they_were_given (texts : List (List Nat)) (given : texts ≠ []) (plain : ∀ text ∈ texts, mark ∉ text) :
    split (join texts) = texts := by
  induction texts with
  | nil => exact absurd rfl given
  | cons text rest ih =>
    cases rest with
    | nil => exact split_of_one text (plain text (by simp))
    | cons next more =>
      have rest := ih (by simp) (fun t m => plain t (List.mem_cons_of_mem _ m))
      simp only [join]
      rw [split_of_first text _ (plain text (by simp)), rest]

inductive Word where
  | kind (number : Nat)
  | index
  | count (number : Nat)
  | text (characters : List Nat)
  deriving DecidableEq, Repr

/-- A node of a path: of a kind with a fixed number of texts, or an index, which has as many as it says. -/
inductive Node where
  | fixed (kind : Nat) (texts : List Word)
  | index (arguments : List Word)

def write : Node → List Word
  | .fixed kind texts => .kind kind :: texts
  | .index arguments => .index :: .count arguments.length :: arguments

/-- `NodeOf`, until there is no text left: `arity` says how many texts a kind has (`path_nodes`). -/
def read (arity : Nat → Nat) : Nat → List Word → Option (List Node)
  | _, [] => some []
  | n + 1, .kind kind :: rest => (read arity n (rest.drop (arity kind))).map (.fixed kind (rest.take (arity kind)) :: ·)
  | n + 1, .index :: .count number :: rest => (read arity n (rest.drop number)).map (.index (rest.take number) :: ·)
  | _, _ => none

/-- .NET makes the nodes FerroUI read, whatever the texts of an index are: also one that is the name of a kind. -/
theorem nodes_are_read_back (arity : Nat → Nat) (nodes : List Node)
    (right : ∀ node ∈ nodes, ∀ kind texts, node = .fixed kind texts → texts.length = arity kind) :
    read arity nodes.length (nodes.flatMap write) = some nodes := by
  induction nodes with
  | nil => simp [read]
  | cons node rest ih =>
    have others := ih (fun n m => right n (List.mem_cons_of_mem _ m))
    cases node with
    | fixed kind texts =>
      have length := right _ (by simp) kind texts rfl
      simp only [List.flatMap_cons, write, List.cons_append, List.length_cons, read]
      rw [List.drop_left' length, List.take_left' length, others]
      rfl
    | index arguments =>
      simp only [List.flatMap_cons, write, List.cons_append, List.length_cons, read]
      rw [List.drop_left' rfl, List.take_left' rfl, others]
      rfl

end FerroLean.Bindings.Avalonia.PathTexts
