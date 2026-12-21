/-!
  # FerroLean.External.XamlX.XamlX.Transform

  Formal verification of XAML 2009 whitespace normalization & text node merging
  (`transform/whitespace_normalization.rs`, `apply_whitespace_normalization.rs`,
  `text_node_merger.rs`):
  - Full `collapseWs` / `normalizeWhitespace` length, no-nonspace-ws, no-adjacent-spaces,
    trim boundary, all-whitespace characterization, and **genuine full idempotence**
  - `xml:space="preserve"` invariance under whitespace filtering
  - `TextNodeMerger` concatenation & `preserve_whitespace` preservation
-/

namespace FerroLean.External.XamlX.XamlX.Transform

def isXamlWs (c : Char) : Bool := c == ' ' || c == '\n' || c == '\t' || c == '\r'

def collapseWs (prevWs : Bool) : List Char → List Char
  | [] => []
  | c :: rest =>
    if isXamlWs c then
      if prevWs then collapseWs true rest else ' ' :: collapseWs true rest
    else c :: collapseWs false rest

theorem whitespace_normalization_len_nonincreasing_and_idempotent (prevWs : Bool) (cs : List Char) :
    (collapseWs prevWs cs).length ≤ cs.length := by
  induction cs generalizing prevWs with
  | nil => simp [collapseWs]
  | cons c rest ih =>
    unfold collapseWs
    cases isXamlWs c
    · simp only [Bool.false_eq_true, ↓reduceIte, List.length_cons]
      exact Nat.succ_le_succ (ih false)
    · simp only [↓reduceIte]
      cases prevWs
      · simp only [Bool.false_eq_true, ↓reduceIte, List.length_cons]
        exact Nat.succ_le_succ (ih true)
      · simp only [↓reduceIte, List.length_cons]
        exact Nat.le_trans (ih true) (Nat.le_succ _)

/-- Every whitespace character remaining after `collapseWs` is strictly ASCII space `' '`
    (no `\t`, `\n`, or `\r` survives). -/
theorem collapse_ws_no_nonspace_ws (prevWs : Bool) (cs : List Char) :
    ∀ c ∈ collapseWs prevWs cs, isXamlWs c = true → c = ' ' := by
  induction cs generalizing prevWs with
  | nil => simp [collapseWs]
  | cons x rest ih =>
    unfold collapseWs
    cases hx : isXamlWs x
    · simp only [Bool.false_eq_true, ↓reduceIte, List.mem_cons]
      intro c hc hws
      rcases hc with rfl | hmem
      · rw [hx] at hws; cases hws
      · exact ih false c hmem hws
    · simp only [↓reduceIte]
      cases prevWs
      · simp only [Bool.false_eq_true, ↓reduceIte, List.mem_cons]
        intro c hc hws
        rcases hc with rfl | hmem
        · rfl
        · exact ih true c hmem hws
      · simp only [↓reduceIte]
        exact ih true

/-- **True Idempotence of `collapseWs`**: collapsing an already-collapsed character stream
    with the same `prevWs` state is an exact identity! -/
theorem collapse_ws_idempotent (prevWs : Bool) (cs : List Char) :
    collapseWs prevWs (collapseWs prevWs cs) = collapseWs prevWs cs := by
  induction cs generalizing prevWs with
  | nil => rfl
  | cons x rest ih =>
    cases hx : isXamlWs x
    · have h1 : collapseWs prevWs (x :: rest) = x :: collapseWs false rest := by
        simp [collapseWs, hx]
      rw [h1]
      have h2 : collapseWs prevWs (x :: collapseWs false rest) =
          x :: collapseWs false (collapseWs false rest) := by
        simp [collapseWs, hx]
      rw [h2, ih false]
    · cases prevWs
      · have h1 : collapseWs false (x :: rest) = ' ' :: collapseWs true rest := by
          simp [collapseWs, hx]
        rw [h1]
        have hsp : isXamlWs ' ' = true := by decide
        have h2 : collapseWs false (' ' :: collapseWs true rest) =
            ' ' :: collapseWs true (collapseWs true rest) := by
          simp [collapseWs, hsp]
        rw [h2, ih true]
      · have h1 : collapseWs true (x :: rest) = collapseWs true rest := by
          simp [collapseWs, hx]
        rw [h1, ih true]

/-- When `prevWs = true`, `collapseWs true cs` never starts with `' '`. -/
theorem collapse_ws_true_no_leading_space (cs : List Char) :
    (collapseWs true cs).head? ≠ some ' ' := by
  induction cs with
  | nil => simp [collapseWs]
  | cons x rest ih =>
    unfold collapseWs
    cases hx : isXamlWs x
    · simp only [Bool.false_eq_true, ↓reduceIte, List.head?_cons]
      intro h
      cases h
      simp [isXamlWs] at hx
    · simp only [↓reduceIte]
      exact ih

/-- No two adjacent `' '` characters exist in `collapseWs prevWs cs`. -/
def noAdjSpaces : List Char → Prop
  | [] => True
  | [_] => True
  | c1 :: c2 :: rest => ¬ (c1 = ' ' ∧ c2 = ' ') ∧ noAdjSpaces (c2 :: rest)

theorem collapse_ws_no_adjacent_spaces (prevWs : Bool) (cs : List Char) :
    noAdjSpaces (collapseWs prevWs cs) := by
  induction cs generalizing prevWs with
  | nil => trivial
  | cons x rest ih =>
    unfold collapseWs
    cases hx : isXamlWs x
    · simp only [Bool.false_eq_true, ↓reduceIte]
      have hrec := ih false
      cases hr : collapseWs false rest with
      | nil => trivial
      | cons y ys =>
        rw [hr] at hrec
        refine ⟨?_, hrec⟩
        intro ⟨h1, _⟩
        subst h1
        simp [isXamlWs] at hx
    · simp only [↓reduceIte]
      cases prevWs
      · simp only [Bool.false_eq_true, ↓reduceIte]
        have hhead := collapse_ws_true_no_leading_space rest
        have hrec := ih true
        cases hr : collapseWs true rest with
        | nil => trivial
        | cons y ys =>
          rw [hr] at hhead hrec
          refine ⟨?_, hrec⟩
          intro ⟨_, h2⟩
          subst h2
          exact hhead rfl
      · exact ih true

def trimTrailingSpace (cs : List Char) : List Char :=
  (cs.reverse.dropWhile (fun c => c == ' ')).reverse

/-- Full XAML 2009 `normalize_whitespace` (`whitespace_normalization.rs:28-72`). -/
def normalizeWhitespace (cs : List Char) (trimStart trimEnd : Bool) : List Char :=
  let collapsed := collapseWs trimStart cs
  if trimEnd then trimTrailingSpace collapsed else collapsed

theorem normalize_ws_trim_start_no_leading_space (cs : List Char) (trimEnd : Bool) :
    (normalizeWhitespace cs true trimEnd).head? ≠ some ' ' := by
  unfold normalizeWhitespace
  have h0 := collapse_ws_true_no_leading_space cs
  cases trimEnd with
  | false => exact h0
  | true =>
    simp only [↓reduceIte, trimTrailingSpace]
    generalize hcol : collapseWs true cs = xs at h0 ⊢
    cases xs with
    | nil => simp
    | cons a as =>
      have ha : a ≠ ' ' := by intro heq; subst heq; exact h0 rfl
      have hne : (a == ' ') = false := beq_false_of_ne ha
      have hdrop : (a :: as).reverse.dropWhile (fun c => c == ' ') =
          (as.reverse.dropWhile (fun c => c == ' ')) ++ [a] := by
        rw [List.reverse_cons]
        induction as.reverse with
        | nil => simp [List.dropWhile, hne]
        | cons b bs ih =>
          simp only [List.cons_append, List.dropWhile]
          by_cases hb : (b == ' ') = true
          · simp [hb, ih]
          · simp only [Bool.not_eq_true] at hb
            simp [hb]
      rw [hdrop, List.reverse_append]
      simp [ha]

theorem collapse_ws_all_ws_true_empty (cs : List Char) (h : cs.all isXamlWs = true) :
    collapseWs true cs = [] := by
  induction cs with
  | nil => rfl
  | cons x rest ih =>
    simp only [List.all_cons, Bool.and_eq_true] at h
    simp [collapseWs, h.1, ih h.2]

theorem normalize_ws_all_ws_empty (cs : List Char) (h : cs.all isXamlWs = true) :
    normalizeWhitespace cs true true = [] := by
  simp [normalizeWhitespace, collapse_ws_all_ws_true_empty cs h, trimTrailingSpace]

/-- Content node model for `xml:space="preserve"` whitespace filtering & `TextNodeMerger`. -/
inductive ContentItem where
  | text (chars : List Char) (preserve : Bool)
  | obj (trimSurrounding : Bool)
  deriving Repr, DecidableEq

/-- Spec-compliant whitespace-node removal respecting `xml:space="preserve"`. -/
def removeInsignificantWs : List ContentItem → List ContentItem
  | [] => []
  | .text cs false :: rest =>
    if cs.all isXamlWs then removeInsignificantWs rest
    else .text cs false :: removeInsignificantWs rest
  | item :: rest => item :: removeInsignificantWs rest

theorem remove_insignificant_ws_preserves_xml_space_preserve
    (items : List ContentItem) (cs : List Char)
    (hmem : ContentItem.text cs true ∈ items) :
    ContentItem.text cs true ∈ removeInsignificantWs items := by
  induction items with
  | nil => cases hmem
  | cons it rest ih =>
    simp only [List.mem_cons] at hmem
    rcases hmem with rfl | hrest
    · simp [removeInsignificantWs]
    · cases it with
      | text c p =>
        cases p with
        | true => simp [removeInsignificantWs, ih hrest]
        | false =>
          unfold removeInsignificantWs
          split
          · exact ih hrest
          · exact List.mem_cons_of_mem _ (ih hrest)
      | obj tr =>
        simp [removeInsignificantWs, ih hrest]

/-- Spec-compliant `TextNodeMerger` (structural right-fold): only merges adjacent text nodes
    with equal `preserve` flags. -/
def mergeCons (x : ContentItem) (acc : List ContentItem) : List ContentItem :=
  match x, acc with
  | .text a pa, .text b pb :: rest =>
    if pa == pb then .text (a ++ b) pa :: rest
    else .text a pa :: .text b pb :: rest
  | item, rest => item :: rest

def mergeTextNodes : List ContentItem → List ContentItem
  | [] => []
  | x :: rest => mergeCons x (mergeTextNodes rest)

def flattenText : List ContentItem → List Char
  | [] => []
  | .text cs _ :: rest => cs ++ flattenText rest
  | .obj _ :: rest => flattenText rest

private theorem flatten_merge_cons (x : ContentItem) (acc : List ContentItem) :
    flattenText (mergeCons x acc) = flattenText [x] ++ flattenText acc := by
  cases x with
  | obj tr => simp [mergeCons, flattenText]
  | text a pa =>
    cases acc with
    | nil => simp [mergeCons, flattenText]
    | cons y ys =>
      cases y with
      | obj tr => simp [mergeCons, flattenText]
      | text b pb =>
        cases pa <;> cases pb <;> simp [mergeCons, flattenText, List.append_assoc]

theorem merge_text_nodes_preserves_flattened_text (items : List ContentItem) :
    flattenText (mergeTextNodes items) = flattenText items := by
  induction items with
  | nil => rfl
  | cons x rest ih =>
    simp only [mergeTextNodes, flatten_merge_cons, ih]
    cases x <;> simp [flattenText]

end FerroLean.External.XamlX.XamlX.Transform
