/-!
  # src/FerroUI.Build.Scan :: `scanner/declarations.rs` (#1817)

  `read_properties` reads the head of `impl Owner [, also [..]] [, on_first_use [..]] { .. }` or
  `impl Owner, fn part { .. }`: after the owner, an optional comma introduces `also [..]`
  (optionally followed by `, on_first_use [..]`), `on_first_use [..]` alone, or `fn name`;
  anything else is an error, and the accessors follow in braces. The model reads the tokens after
  the owner and answers the tokens left for the accessors, or `none` for an error.
-/

namespace FerroLean.Src.FerroUI.Build.Scan.DeclarationsP17

/-- The tokens the head is made of. -/
inductive Tok
  | comma | also | onFirstUse | fnKw | ident | bracket | brace | other
  deriving DecidableEq, Repr

/-- The head after the owner (`declarations.rs` L212-L228). -/
def head : List Tok → Option (List Tok)
  | .comma :: .also :: .bracket :: .comma :: .onFirstUse :: .bracket :: rest => some rest
  | .comma :: .also :: .bracket :: .comma :: _ => none
  | .comma :: .also :: .bracket :: rest => some rest
  | .comma :: .onFirstUse :: .bracket :: rest => some rest
  | .comma :: .fnKw :: .ident :: rest => some rest
  | .comma :: _ => none
  | rest => some rest

/-- The declaration is read when the accessors in braces end it. -/
def accepts (ts : List Tok) : Bool :=
  match head ts with
  | some [.brace] => true
  | _ => false

/-- `declarations.rs` (L202-L230): the head takes the five forms (none, `also`, `also` then
    `on_first_use`, `on_first_use`, `fn name`) and refuses `on_first_use` before `also`, `fn` after
    `also`, a comma after `also` without `on_first_use`, and any other word after the comma,
    whatever follows it. -/
theorem build_scan_properties_head_forms (rest : List Tok) :
    accepts [.brace] = true ∧
    accepts [.comma, .also, .bracket, .brace] = true ∧
    accepts [.comma, .also, .bracket, .comma, .onFirstUse, .bracket, .brace] = true ∧
    accepts [.comma, .onFirstUse, .bracket, .brace] = true ∧
    accepts [.comma, .fnKw, .ident, .brace] = true ∧
    accepts [.comma, .onFirstUse, .bracket, .comma, .also, .bracket, .brace] = false ∧
    accepts [.comma, .also, .bracket, .comma, .fnKw, .ident, .brace] = false ∧
    accepts [.comma, .also, .bracket, .comma, .brace] = false ∧
    head (.comma :: .other :: rest) = none ∧
    head (.comma :: .onFirstUse :: .bracket :: rest) = some rest := by
  refine ⟨by decide, by decide, by decide, by decide, by decide, by decide, by decide, by decide,
    rfl, rfl⟩

end FerroLean.Src.FerroUI.Build.Scan.DeclarationsP17
