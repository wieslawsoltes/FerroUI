import FerroLean.Core.Models.BoardAndRibbonComponents
import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.External.XamlX.XamlX.Ast

  Formal verification of `external/XamlX/src/XamlX/ast/`:
  - `XamlNamespaceScope` parent-chain lookup, flattening equivalence, `xmlns=""` undeclaration,
    and deduplicated outermost-first load conditions
  - `XamlAstXmlTypeReference` structural equality including `generic_arguments`
  - AST visitor `visit_node` parent-stack restoration (on both `Ok` and `Err`) and skip short-circuit
-/

namespace FerroLean.External.XamlX.XamlX.Ast
open FerroLean.Core.Models.BoardAndRibbonComponents
open FerroLean.Core.Models.HitTestAndPointer

private theorem alist_lookup_append (a b : List (String × String)) (k : String) :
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

theorem xaml_ns_empty_extend_shares_parent (p : XamlNsScope) :
    XamlNsScope.extend (some p) [] = p := rfl

theorem xaml_ns_lookup_local_shadows_parent (p : XamlNsScope)
    (decls : List (String × String)) (alias uri : String)
    (hlocal : alistLookup decls alias = some uri) :
    (XamlNsScope.child p decls none).lookup alias = some uri := by
  simp [XamlNsScope.lookup, hlocal]

/-- Default namespace undeclaration (`xmlns=""`) shadows any inherited default namespace. -/
theorem xmlns_empty_undeclaration_shadows_parent (p : XamlNsScope) :
    (XamlNsScope.child p [("", "")] none).lookup "" = some "" := by
  simp [XamlNsScope.lookup, alistLookup]

/-- **XamlX Flattening Equivalence**: `aliases()` agrees point-for-point with recursive `lookup`. -/
theorem xaml_ns_aliases_eq_lookup (scope : XamlNsScope) (alias : String) :
    alistLookup scope.aliases alias = scope.lookup alias := by
  induction scope with
  | root decls cond => rfl
  | child parent decls cond ih =>
    simp only [XamlNsScope.aliases, XamlNsScope.lookup]
    rw [alist_lookup_append, ih]
    rfl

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

theorem xaml_ns_load_conditions_nodup (scope : XamlNsScope) :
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

/-- Structural `XamlAstXmlTypeReference` including `generic_arguments` (`ast/xml.rs:73-93`). -/
inductive XmlTypeRef where
  | mk (ns : Option String) (name : String) (isMe : Bool) (genericArgs : List XmlTypeRef)
  deriving Repr

mutual
  def xmlTypeRefEq : XmlTypeRef → XmlTypeRef → Bool
    | .mk ns1 n1 me1 g1, .mk ns2 n2 me2 g2 =>
      (ns1 == ns2) && (n1 == n2) && (me1 == me2) && xmlTypeRefListEq g1 g2

  def xmlTypeRefListEq : List XmlTypeRef → List XmlTypeRef → Bool
    | [], [] => true
    | a :: as, b :: bs => xmlTypeRefEq a b && xmlTypeRefListEq as bs
    | _, _ => false
end

theorem xml_type_ref_distinguishes_generic_args (ns : Option String) (name : String)
    (arg1 arg2 : XmlTypeRef) (hne : xmlTypeRefEq arg1 arg2 = false) :
    xmlTypeRefEq (.mk ns name false [arg1]) (.mk ns name false [arg2]) = false := by
  simp [xmlTypeRefEq, xmlTypeRefListEq, hne]

/-- Abstract AST visitor `visit_node` (`ast/common.rs:362-376`):
    pushes node before visiting children and restores parent stack on both `Ok` and `Err`. -/
structure VisitTrace where
  parents : List Nat
  visited : Nat
  deriving Repr, DecidableEq

def visitStep (st : VisitTrace) (nodeId : Nat) (skipped : Bool)
    (visitChildren : List Nat → Except String (List Nat × Nat)) :
    Except String VisitTrace × List Nat :=
  if skipped then (.ok st, st.parents)
  else
    let pushed := nodeId :: st.parents
    match visitChildren pushed with
    | .ok (stkAfter, cnt) =>
      let restored := stkAfter.tail
      (.ok ⟨restored, st.visited + 1 + cnt⟩, restored)
    | .error e =>
      let restored := pushed.tail
      (.error e, restored)

theorem visit_node_skips_when_marked_skipped (st : VisitTrace) (nid : Nat)
    (vc : List Nat → Except String (List Nat × Nat)) :
    (visitStep st nid true vc).1 = .ok st ∧ (visitStep st nid true vc).2 = st.parents := by
  simp [visitStep]

theorem visit_node_restores_parent_stack_on_error (st : VisitTrace) (nid : Nat) (err : String)
    (vc : List Nat → Except String (List Nat × Nat))
    (herr : vc (nid :: st.parents) = .error err) :
    (visitStep st nid false vc).2 = st.parents := by
  simp [visitStep, herr]

theorem visit_node_restores_parent_stack_on_ok (st : VisitTrace) (nid : Nat) (cnt : Nat)
    (vc : List Nat → Except String (List Nat × Nat))
    (hok : vc (nid :: st.parents) = .ok (nid :: st.parents, cnt)) :
    (visitStep st nid false vc).2 = st.parents := by
  simp [visitStep, hok]

end FerroLean.External.XamlX.XamlX.Ast
