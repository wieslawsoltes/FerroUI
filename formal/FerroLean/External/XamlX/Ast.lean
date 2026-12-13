import FerroLean.Core.Models.BoardAndRibbonComponents
import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.External.XamlX.Ast
-/

namespace FerroLean.Controls

/-- `XamlNamespaceScope::new`: empty declarations reuse parent handle (`namespace_scope.rs:24-36`). -/
def XamlNsScope.extend (parent : Option XamlNsScope) (decls : List (String × String)) : XamlNsScope :=
  match parent with
  | some p => if decls.isEmpty then p else .child p decls none
  | none => .root decls none

/-- Flattened alias table (`namespace_scope.rs:67-77`), local declarations precede parent. -/
def XamlNsScope.aliases : XamlNsScope → List (String × String)
  | .root decls _ => decls
  | .child parent decls _ => decls ++ parent.aliases

private theorem alistLookup_append (a b : List (String × String)) (k : String) :
    alistLookup (a ++ b) k =
      match alistLookup a k with
      | some v => some v
      | none => alistLookup b k := by
  induction a with
  | nil => simp [alistLookup]
  | cons kv rest ih =>
    rcases kv with ⟨k', v⟩
    simp only [List.cons_append, alistLookup]
    split
    · rfl
    · exact ih

theorem xamlNs_empty_extend_shares_parent (p : XamlNsScope) :
    XamlNsScope.extend (some p) [] = p := rfl

theorem xamlNs_lookup_local_shadows_parent (p : XamlNsScope)
    (decls : List (String × String)) (alias uri : String)
    (hlocal : alistLookup decls alias = some uri) :
    (XamlNsScope.child p decls none).lookup alias = some uri := by
  simp [XamlNsScope.lookup, hlocal]

/-- **XamlX Flattening Equivalence**: `aliases()` agrees point-for-point with recursive `lookup`. -/
theorem xamlNs_aliases_eq_lookup (scope : XamlNsScope) (alias : String) :
    alistLookup scope.aliases alias = scope.lookup alias := by
  induction scope with
  | root decls cond => rfl
  | child parent decls cond ih =>
    simp only [XamlNsScope.aliases, XamlNsScope.lookup]
    rw [alistLookup_append, ih]
    rfl

/-- Outermost-first deduplicated conditional-namespace guard list (`namespace_scope.rs:49-57`). -/
def appendUnique (xs : List Nat) (c : Nat) : List Nat :=
  if c ∈ xs then xs else xs ++ [c]

def XamlNsScope.loadConditions : XamlNsScope → List Nat
  | .root _ none => []
  | .root _ (some c) => [c]
  | .child parent _ none => parent.loadConditions
  | .child parent _ (some c) => appendUnique parent.loadConditions c

private theorem pairwise_append_singleton {α : Type} {R : α → α → Prop}
    (xs : List α) (x : α) (hxs : xs.Pairwise R) (hall : ∀ y ∈ xs, R y x) :
    (xs ++ [x]).Pairwise R := by
  induction xs with
  | nil => simp
  | cons y ys ih =>
    cases hxs with
    | cons hy hys =>
      simp only [List.cons_append]
      apply List.Pairwise.cons
      · intro z hz
        simp only [List.mem_append, List.mem_singleton] at hz
        rcases hz with hzy | rfl
        · exact hy z hzy
        · exact hall y (List.mem_cons_self _ _)
      · exact ih hys (fun z hz => hall z (List.mem_cons_of_mem _ hz))

theorem xamlNs_loadConditions_nodup (scope : XamlNsScope) :
    scope.loadConditions.Pairwise (· ≠ ·) := by
  induction scope with
  | root _ cond =>
    cases cond <;> simp [XamlNsScope.loadConditions]
  | child parent _ cond ih =>
    cases cond with
    | none => exact ih
    | some c =>
      simp only [XamlNsScope.loadConditions, appendUnique]
      split
      · exact ih
      · rename_i hnotmem
        exact pairwise_append_singleton _ c ih (fun y hy heq => hnotmem (heq ▸ hy))

end FerroLean.Controls

namespace FerroLean.Xaml

/-- XML Namespace scope stack (`XamlNamespaceScope`). -/
abbrev NsScope := List (List (String × String))

def nsPush (stack : NsScope) (frame : List (String × String)) : NsScope :=
  frame :: stack

def nsPop : NsScope → NsScope
  | [] => []
  | _ :: rest => rest

def nsLookup (key : String) : NsScope → Option String
  | [] => none
  | frame :: rest =>
    match frame.find? (fun p => p.1 == key) with
    | some (_, v) => some v
    | none        => nsLookup key rest

/-- Pushing a namespace scope and popping it restores the exact prior scope. -/
theorem ns_pop_push (stack : NsScope) (frame : List (String × String)) :
    nsPop (nsPush stack frame) = stack := rfl

/-- Inner namespace declarations shadow outer declarations for the same prefix. -/
theorem ns_inner_shadows_outer (stack : NsScope) (k v : String) :
    nsLookup k (nsPush stack [(k, v)]) = some v := by
  simp [nsPush, nsLookup, List.find?]

end FerroLean.Xaml
