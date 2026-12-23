/-!
  # FerroLean.External.XamlX.XamlX.Parsers

  Formal verification of XAML 2006/2009 lexical & structural parsing in
  `external/XamlX/src/XamlX/parsers/`:
  - Element/extension nesting bounds (`MAX_ELEMENT_DEPTH = 256`, `MAX_EXTENSION_DEPTH = 128`)
  - Markup extension positional-before-named argument grammar
  - `LineIndex` line-break monotonicity & `blank_document_type` newline preservation
  - `split_conditional_namespace` canonicality & `XamlLoadCondition` prefix preservation
  - `CommaSeparatedParenthesesTreeParser` stack invariants & balanced-paren soundness
-/

namespace FerroLean.External.XamlX.XamlX.Parsers

def XAML_MAX_EXTENSION_DEPTH : Nat := 128
def XAML_MAX_ELEMENT_DEPTH : Nat := 256

/-- Guarded recursive depth check matching `XDocumentXamlParser` (`MAX_ELEMENT_DEPTH = 256`)
    and `SystemXamlMarkupExtensionParser` (`MAX_EXTENSION_DEPTH = 128`). -/
def checkNestingDepth (depth maxDepth : Nat) : Bool :=
  decide (depth ≤ maxDepth)

theorem xaml_depth_bound_rejects_overflow (maxDepth : Nat) :
    checkNestingDepth (maxDepth + 1) maxDepth = false := by
  simp [checkNestingDepth]

/-- Markup extension argument grammar (`SystemXamlMarkupExtensionParser`):
    forbids positional arguments after any named property (`Prop=Value`). -/
inductive MeArg where
  | positional (val : String)
  | named (prop val : String)
  deriving Repr, DecidableEq

def validateMeArgs : Bool → List MeArg → Bool
  | _, [] => true
  | false, .positional _ :: rest => validateMeArgs false rest
  | true,  .positional _ :: _    => false
  | _,     .named _ _ :: rest    => validateMeArgs true rest

/-- Once a named property appears in a markup extension, no positional argument may follow. -/
theorem me_args_rejects_positional_after_named (p v pos : String) (rest : List MeArg) :
    validateMeArgs false (.named p v :: .positional pos :: rest) = false := rfl

/-- All-positional followed by all-named arguments are always valid. -/
theorem me_args_accepts_positional_then_named (ps : List String) (ns : List (String × String)) :
    validateMeArgs false (ps.map MeArg.positional ++ ns.map (fun p => MeArg.named p.1 p.2)) = true := by
  induction ps with
  | nil =>
    simp only [List.map, List.nil_append]
    suffices ∀ (seen : Bool) (l : List (String × String)),
        validateMeArgs seen (l.map (fun p => MeArg.named p.1 p.2)) = true from this false ns
    intro seen l
    induction l generalizing seen with
    | nil => cases seen <;> rfl
    | cons x xs ih => cases seen <;> simp [List.map, validateMeArgs, ih]
  | cons p ps ih =>
    simp [List.map, validateMeArgs, ih]

/-- `blank_document_type` (`x_document_xaml_parser.rs:967-973`) replaces every non-CR/LF
    character inside the DOCTYPE slice with `' '`. -/
def blankDoctypeChar (c : Char) : Char :=
  if c == '\r' || c == '\n' then c else ' '

def blankDoctypeSlice (cs : List Char) : List Char :=
  cs.map blankDoctypeChar

def isLineBreak (c : Char) : Bool :=
  c == '\r' || c == '\n'

theorem blank_doctype_preserves_length (cs : List Char) :
    (blankDoctypeSlice cs).length = cs.length := by
  simp [blankDoctypeSlice]

theorem blank_doctype_preserves_line_breaks (cs : List Char) :
    (blankDoctypeSlice cs).map isLineBreak = cs.map isLineBreak := by
  induction cs with
  | nil => rfl
  | cons c rest ih =>
    simp only [blankDoctypeSlice, List.map_cons, blankDoctypeChar, isLineBreak] at ih ⊢
    by_cases h : (c == '\r' || c == '\n') = true
    · simp [h, ih]
    · simp only [Bool.not_eq_true] at h
      simp [h, ih]

/-- Count of line breaks (`\r\n` counted once, standalone `\r` or `\n` counted once)
    in a stream with `prevCr` state, matching `LineIndex::new` (`x_document_xaml_parser.rs:55-97`). -/
def countLineBreaksAux (prevCr : Bool) : List Char → Nat
  | [] => 0
  | c :: rest =>
    if c == '\r' then 1 + countLineBreaksAux true rest
    else if c == '\n' then (if prevCr then 0 else 1) + countLineBreaksAux false rest
    else countLineBreaksAux false rest

def countLineBreaks (cs : List Char) : Nat :=
  countLineBreaksAux false cs

theorem line_breaks_append_ge_left (a b : List Char) (prevCr : Bool) :
    countLineBreaksAux prevCr a ≤ countLineBreaksAux prevCr (a ++ b) := by
  induction a generalizing prevCr with
  | nil => simp [countLineBreaksAux]
  | cons c rest ih =>
    simp only [List.cons_append, countLineBreaksAux]
    split
    · exact Nat.add_le_add_left (ih true) 1
    · split
      · exact Nat.add_le_add_left (ih false) _
      · exact ih false

/-- Conditional XML namespace representation (`parsers/conditional_namespace.rs`). -/
structure CondNs where
  base : String
  prefixOpt : Option String
  name : String
  arg : String
  deriving Repr, DecidableEq

/-- Canonical load-condition identity preserving optional custom prefix. -/
structure LoadCondKey where
  prefixOpt : Option String
  name : String
  arg : String
  deriving Repr, DecidableEq

theorem load_condition_prefix_distinguishes (p1 p2 : Option String) (n a : String) (hne : p1 ≠ p2) :
    LoadCondKey.mk p1 n a ≠ LoadCondKey.mk p2 n a := by
  intro h
  cases h
  exact hne rfl

/-- Pure `split_conditional_namespace` (`conditional_namespace.rs:60-86`). -/
def isIdentStart (c : Char) : Bool := c.isAlpha || c == '_'
def isIdentCont (c : Char) : Bool := c.isAlphanum || c == '_'

def parseIdent (s : String) : Option String :=
  match s.toList with
  | [] => none
  | c :: rest =>
    if isIdentStart c && rest.all isIdentCont then some s else none

def splitConditionalNamespace (ns : String) : Option CondNs :=
  match ns.splitOn "?" with
  | [base, rhs] =>
    if base.isEmpty then none
    else
      let rhsTrim := rhs.trimAscii.toString
      match rhsTrim.splitOn "(" with
      | [head, tail] =>
        if !tail.endsWith ")" then none
        else
          let arg := (tail.dropEnd 1).toString.trimAscii.toString
          let headTrim := head.trimAscii.toString
          match headTrim.splitOn ":" with
          | [nameOnly] =>
            match parseIdent nameOnly.trimAscii.toString with
            | some nm => some ⟨base, none, nm, arg⟩
            | none => none
          | [pfx, nm] =>
            match parseIdent pfx.trimAscii.toString, parseIdent nm.trimAscii.toString with
            | some p, some n => some ⟨base, some p, n, arg⟩
            | _, _ => none
          | _ => none
      | _ => none
  | _ => none

theorem split_conditional_namespace_rejects_no_qmark (s : String)
    (h : s.splitOn "?" = [s]) :
    splitConditionalNamespace s = none := by
  simp [splitConditionalNamespace, h]

theorem split_conditional_namespace_rejects_empty_base_part (s rhs : String)
    (h : s.splitOn "?" = ["", rhs]) :
    splitConditionalNamespace s = none := by
  have hempty : "".isEmpty = true := rfl
  simp [splitConditionalNamespace, h, hempty]

/-- Abstract stack machine for `CommaSeparatedParenthesesTreeParser`
    (`parsers/comma_separated_parentheses_tree_parser.rs:41-113`), tracking
    stack depth `≥ 1` and `afterClosing` state, plus a strict depth cap. -/
structure ParenState where
  depth : Nat           -- current stack depth (initial root = 1)
  afterClosing : Bool
  deriving Repr, DecidableEq

inductive ParenError where
  | unmatchedClose
  | invalidAfterClose
  | depthExceeded
  | unclosedOpen
  deriving Repr, DecidableEq

def isParenWs (c : Char) : Bool := c == ' ' || c == '\t' || c == '\n' || c == '\r'

def parenStep (maxDepth : Nat) (st : ParenState) (ch : Char) : Except ParenError ParenState :=
  if ch == ',' then
    if st.depth = 0 then .error .unmatchedClose
    else .ok ⟨st.depth, false⟩
  else if st.afterClosing && isParenWs ch then
    .ok st
  else if ch == ')' then
    if st.depth ≤ 1 then .error .unmatchedClose
    else .ok ⟨st.depth - 1, true⟩
  else if st.afterClosing then
    .error .invalidAfterClose
  else if ch == '(' then
    if st.depth ≥ maxDepth then .error .depthExceeded
    else .ok ⟨st.depth + 1, false⟩
  else
    .ok ⟨st.depth, false⟩

def parenRun (maxDepth : Nat) (st : ParenState) : List Char → Except ParenError ParenState
  | [] => .ok st
  | c :: cs =>
    match parenStep maxDepth st c with
    | .error e => .error e
    | .ok st' => parenRun maxDepth st' cs

def parenRunStrict (maxDepth : Nat) (cs : List Char) : Except ParenError Unit :=
  match parenRun maxDepth ⟨1, false⟩ cs with
  | .error e => .error e
  | .ok st => if st.depth = 1 then .ok () else .error .unclosedOpen

theorem paren_step_preserves_depth_bounds (maxDepth : Nat) (st st' : ParenState) (ch : Char)
    (hge : 1 ≤ st.depth) (hle : st.depth ≤ maxDepth)
    (hstep : parenStep maxDepth st ch = .ok st') :
    1 ≤ st'.depth ∧ st'.depth ≤ maxDepth := by
  unfold parenStep at hstep
  by_cases h1 : (ch == ',') = true
  · simp only [h1, ↓reduceIte] at hstep
    have hnz : st.depth ≠ 0 := by omega
    simp only [hnz, ↓reduceIte, Except.ok.injEq] at hstep
    subst hstep; exact ⟨hge, hle⟩
  · simp only [h1, Bool.false_eq_true, ↓reduceIte] at hstep
    by_cases h2 : (st.afterClosing && isParenWs ch) = true
    · simp only [h2, ↓reduceIte, Except.ok.injEq] at hstep
      subst hstep; exact ⟨hge, hle⟩
    · simp only [h2, Bool.false_eq_true, ↓reduceIte] at hstep
      by_cases h3 : (ch == ')') = true
      · simp only [h3, ↓reduceIte] at hstep
        by_cases hle1 : st.depth ≤ 1
        · simp [hle1] at hstep
        · simp only [hle1, ↓reduceIte, Except.ok.injEq] at hstep
          subst hstep; simp; omega
      · simp only [h3, Bool.false_eq_true, ↓reduceIte] at hstep
        by_cases h4 : st.afterClosing = true
        · simp [h4] at hstep
        · simp only [h4, Bool.false_eq_true, ↓reduceIte] at hstep
          by_cases h5 : (ch == '(') = true
          · simp only [h5, ↓reduceIte] at hstep
            by_cases hgeM : st.depth ≥ maxDepth
            · simp [hgeM] at hstep
            · simp only [hgeM, ↓reduceIte, Except.ok.injEq] at hstep
              subst hstep; simp; omega
          · simp only [h5, Bool.false_eq_true, ↓reduceIte, Except.ok.injEq] at hstep
            subst hstep; exact ⟨hge, hle⟩

theorem paren_run_preserves_depth_bounds (maxDepth : Nat) (st st' : ParenState) (cs : List Char)
    (hge : 1 ≤ st.depth) (hle : st.depth ≤ maxDepth)
    (hrun : parenRun maxDepth st cs = .ok st') :
    1 ≤ st'.depth ∧ st'.depth ≤ maxDepth := by
  induction cs generalizing st with
  | nil => cases hrun; exact ⟨hge, hle⟩
  | cons c rest ih =>
    unfold parenRun at hrun
    cases hstep : parenStep maxDepth st c with
    | error e => rw [hstep] at hrun; cases hrun
    | ok st1 =>
      rw [hstep] at hrun
      have hb := paren_step_preserves_depth_bounds maxDepth st st1 c hge hle hstep
      exact ih st1 hb.1 hb.2 hrun

theorem paren_strict_rejects_unclosed_open :
    parenRunStrict 64 ['A', '(', 'B'] = .error .unclosedOpen := rfl

theorem paren_strict_rejects_unmatched_close :
    parenRunStrict 64 ['A', ')'] = .error .unmatchedClose := rfl

theorem paren_strict_rejects_char_after_close :
    parenRunStrict 64 ['A', '(', 'B', ')', 'C'] = .error .invalidAfterClose := rfl

theorem paren_strict_accepts_nested_generic_args :
    parenRunStrict 64 ['A', ',', 'B', '(', 'C', ',', 'D', '(', 'E', ')', ')', ',', 'F'] = .ok () := rfl

end FerroLean.External.XamlX.XamlX.Parsers
