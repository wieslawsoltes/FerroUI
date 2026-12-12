/-!
  # FerroLean.Core.Models.BoardAndRibbonComponents
-/

namespace FerroLean.Controls

/-- Association-list lookup (`HashMap::get` model with head-wins shadowing). -/
def alistLookup (m : List (String × String)) (k : String) : Option String :=
  match m with
  | [] => none
  | (k', v) :: rest => if k' == k then some v else alistLookup rest k

/-- Immutable lexical XML namespace scope (`ast/namespace_scope.rs`). -/
inductive XamlNsScope
  | root (decls : List (String × String)) (cond : Option Nat)
  | child (parent : XamlNsScope) (decls : List (String × String)) (cond : Option Nat)
  deriving Repr, DecidableEq

/-- Recursive lexical lookup (`namespace_scope.rs:59-64`). -/
def XamlNsScope.lookup : XamlNsScope → String → Option String
  | .root decls _, alias => alistLookup decls alias
  | .child parent decls _, alias =>
    match alistLookup decls alias with
    | some v => some v
    | none => parent.lookup alias

end FerroLean.Controls
