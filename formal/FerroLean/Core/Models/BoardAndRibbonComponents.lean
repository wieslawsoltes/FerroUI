/-!
  # FerroLean.Core.Models.BoardAndRibbonComponents
-/

namespace FerroLean.Core.Models.BoardAndRibbonComponents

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

def XamlNsScope.extend (parent : Option XamlNsScope) (decls : List (String × String)) : XamlNsScope :=
  match parent with
  | some p => if decls.isEmpty then p else .child p decls none
  | none => .root decls none

def XamlNsScope.aliases : XamlNsScope → List (String × String)
  | .root decls _ => decls
  | .child parent decls _ => decls ++ parent.aliases

def appendUnique (xs : List Nat) (c : Nat) : List Nat :=
  if c ∈ xs then xs else xs ++ [c]

def XamlNsScope.loadConditions : XamlNsScope → List Nat
  | .root _ none => []
  | .root _ (some c) => [c]
  | .child parent _ none => parent.loadConditions
  | .child parent _ (some c) => appendUnique parent.loadConditions c

end FerroLean.Core.Models.BoardAndRibbonComponents
