/-!
  # FerroLean.External.XamlX.XamlX.MarkupCompatibility

  Formal verification of ECMA-376 Part 3 Markup Compatibility (`compatible_xml_reader.rs`)
  and XML `xml:space` lexical inheritance (`x_document_xaml_parser.rs`):
  - `mc:Ignorable` scope push/pop exact restoration & child monotonicity
  - `MARKUP_COMPATIBILITY_NAMESPACE` & `known_namespaces` precedence
  - Namespace remapping memoization & idempotence
  - `mc:AlternateContent` / `mc:Choice` / `mc:Fallback` deterministic selection
  - `xml:space="default" | "preserve"` lexical scoping
-/

namespace FerroLean.External.XamlX.XamlX.MarkupCompatibility

def MC_NAMESPACE : String :=
  "http://schemas.openxmlformats.org/markup-compatibility/2006"

/-- Pure state mirror of `CompatibleXmlReader` (`parsers/compatible_xml_reader.rs:14-86`). -/
structure McState where
  compatible : List (String × String)
  known : List String
  scopeStack : List (List String)
  scopeIgnore : List String
  deriving Repr, DecidableEq

def mapLookup (m : List (String × String)) (k : String) : Option String :=
  match m.find? (fun p => p.1 == k) with
  | some (_, v) => some v
  | none => none

def appendDistinct (base : List String) : List String → List String
  | [] => base
  | x :: xs =>
    if base.contains x then appendDistinct base xs
    else appendDistinct (base ++ [x]) xs

def McState.pushScope (st : McState) (newIgnored : List String) : McState :=
  { st with
    scopeStack := st.scopeIgnore :: st.scopeStack
    scopeIgnore := appendDistinct st.scopeIgnore newIgnored }

def McState.popScope (st : McState) : McState :=
  match st.scopeStack with
  | [] => st
  | prev :: rest => { st with scopeStack := rest, scopeIgnore := prev }

def McState.shouldIgnore (st : McState) (ns : String) : Bool :=
  if ns == MC_NAMESPACE then true
  else if st.known.contains ns then false
  else st.scopeIgnore.contains ns

def McState.getMapped (st : McState) (ns : String) : String × McState :=
  match mapLookup st.compatible ns with
  | some mapped =>
    let known' := if st.known.contains mapped then st.known else mapped :: st.known
    (mapped, { st with known := known' })
  | none => (ns, st)

theorem mc_pop_push_restores_ignorable_stack (st : McState) (newIgnored : List String) :
    (st.pushScope newIgnored).popScope = st := by
  simp [McState.pushScope, McState.popScope]

private theorem contains_append_left (xs ys : List String) (x : String)
    (h : xs.contains x = true) :
    (xs ++ ys).contains x = true := by
  have hm : x ∈ xs := List.mem_of_elem_eq_true h
  exact List.elem_eq_true_of_mem (List.mem_append_left ys hm)

private theorem mem_append_distinct_left (base extra : List String) (x : String)
    (h : base.contains x = true) :
    (appendDistinct base extra).contains x = true := by
  induction extra generalizing base with
  | nil => exact h
  | cons y ys ih =>
    unfold appendDistinct
    split
    · exact ih base h
    · exact ih (base ++ [y]) (contains_append_left base [y] x h)

theorem mc_ignorable_monotone_in_child_scope (st : McState) (newIgnored : List String) (ns : String)
    (h : st.shouldIgnore ns = true) :
    (st.pushScope newIgnored).shouldIgnore ns = true := by
  unfold McState.shouldIgnore at h ⊢
  simp only [McState.pushScope]
  cases hmc : (ns == MC_NAMESPACE)
  · rw [hmc] at h
    simp only [Bool.false_eq_true, ↓reduceIte] at h ⊢
    cases hkn : st.known.contains ns
    · rw [hkn] at h
      simp only [Bool.false_eq_true, ↓reduceIte] at h ⊢
      exact mem_append_distinct_left st.scopeIgnore newIgnored ns h
    · rw [hkn] at h
      simp at h
  · simp

theorem mc_namespace_always_ignored (st : McState) :
    st.shouldIgnore MC_NAMESPACE = true := by
  simp [McState.shouldIgnore]

theorem mc_known_namespace_never_ignored (st : McState) (ns : String)
    (hne : ns ≠ MC_NAMESPACE) (hkn : st.known.contains ns = true) :
    st.shouldIgnore ns = false := by
  unfold McState.shouldIgnore
  have h1 : (ns == MC_NAMESPACE) = false := beq_false_of_ne hne
  rw [h1, hkn]
  rfl

theorem mc_get_mapped_marks_target_known (st : McState) (ns mapped : String)
    (hm : mapLookup st.compatible ns = some mapped)
    (hne : mapped ≠ MC_NAMESPACE) :
    (st.getMapped ns).1 = mapped ∧ (st.getMapped ns).2.shouldIgnore mapped = false := by
  unfold McState.getMapped
  rw [hm]
  refine ⟨rfl, ?_⟩
  apply mc_known_namespace_never_ignored _ mapped hne
  dsimp only
  split
  · assumption
  · exact List.elem_eq_true_of_mem (List.mem_cons_self mapped st.known)

/-- ECMA-376 §10.2 `mc:AlternateContent` deterministic selection:
    selects the first `Choice` whose required namespaces are all understood,
    otherwise selects `Fallback` if present. -/
structure McChoice where
  requires : List String
  bodyId : Nat
  deriving Repr, DecidableEq

def selectAlternateContent (understood : List String)
    (choices : List McChoice) (fallback : Option Nat) : Option Nat :=
  match choices with
  | [] => fallback
  | ch :: rest =>
    if ch.requires.all (fun ns => understood.contains ns) then some ch.bodyId
    else selectAlternateContent understood rest fallback

theorem mc_alternate_content_falls_back_when_no_choice_matches (understood : List String)
    (choices : List McChoice) (fb : Option Nat)
    (hnone : ∀ c ∈ choices, c.requires.all (fun ns => understood.contains ns) = false) :
    selectAlternateContent understood choices fb = fb := by
  induction choices with
  | nil => rfl
  | cons ch rest ih =>
    unfold selectAlternateContent
    have hch := hnone ch (List.mem_cons_self _ _)
    rw [hch]
    simp only [Bool.false_eq_true, ↓reduceIte]
    exact ih (fun c hc => hnone c (List.mem_cons_of_mem _ hc))

theorem mc_alternate_content_first_matching_choice_wins (understood : List String)
    (ch : McChoice) (rest : List McChoice) (fb : Option Nat)
    (hmatch : ch.requires.all (fun ns => understood.contains ns) = true) :
    selectAlternateContent understood (ch :: rest) fb = some ch.bodyId := by
  unfold selectAlternateContent
  rw [hmatch]
  rfl

/-- XML `xml:space` lexical inheritance (`x_document_xaml_parser.rs:47-51, 949-963`). -/
inductive XmlSpace where
  | none
  | default
  | preserve
  deriving Repr, DecidableEq

def effectiveXmlSpace (inherited declared : XmlSpace) : XmlSpace :=
  match declared with
  | .none => inherited
  | .default => .default
  | .preserve => .preserve

theorem xml_space_inheritance_and_override (inherited : XmlSpace) :
    effectiveXmlSpace inherited .none = inherited ∧
    effectiveXmlSpace inherited .default = .default ∧
    effectiveXmlSpace inherited .preserve = .preserve := by
  simp [effectiveXmlSpace]

end FerroLean.External.XamlX.XamlX.MarkupCompatibility
