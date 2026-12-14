/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings

  Formal verification of FerroUI XamlX selector/query LCA typing, control-template priority,
  compiled binding source exclusivity, command overload resolution, and `{x:Bind}` path rules:
  - `XamlIlOrSelectorNode::target_type` & `common_target_type` `none`-absorbing LCA soundness
  - `ControlTemplatePriorityTransformer` 2-argument setter bounds safety
  - `RelativeSource` source-property mutual exclusion & 1-based `AncestorLevel` lowering
  - `get_best_command_method` deterministic overload selection & ambiguity detection
  - `{x:Bind}` leaf-only function & `TwoWay` writability invariants
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings

/-- Finite class/interface hierarchy for `OrSelector` / `ContainerQuery` LCA verification. -/
inductive SelTy where
  | object
  | control
  | button
  | textBox
  | iFoo
  deriving Repr, DecidableEq

def SelTy.baseType : SelTy → Option SelTy
  | .button => some .control
  | .textBox => some .control
  | .control => some .object
  | .object => none
  | .iFoo => none

def SelTy.isAssignableFrom (dst src : SelTy) : Bool :=
  if dst == src then true
  else match dst, src with
  | .object, .control | .object, .button | .object, .textBox => true
  | .control, .button | .control, .textBox => true
  | .iFoo, .button => true
  | _, _ => false

def lcaStepFuel : Nat → SelTy → SelTy → Option SelTy
  | 0, _, _ => none
  | n + 1, cur, tgt =>
    if cur.isAssignableFrom tgt then some cur
    else match cur.baseType with
    | none => none
    | some b => lcaStepFuel n b tgt

/-- Fixed `common_target_type` (`ferro_xaml_il_selector_transformer.rs:1134-1154`,
    `ferro_xaml_il_query_transformer.rs:616-636`): short-circuits to `none` immediately
    when two alternatives have no common ancestor (never resetting `none` on later items!). -/
def commonTargetTypeAux : SelTy → List (Option SelTy) → Option SelTy
  | cur, [] => some cur
  | _, none :: _ => none
  | cur, some tgt :: rest =>
    match lcaStepFuel 4 cur tgt with
    | none => none
    | some lca => commonTargetTypeAux lca rest

def commonTargetType : List (Option SelTy) → Option SelTy
  | [] => none
  | none :: _ => none
  | some first :: rest => commonTargetTypeAux first rest

private theorem lca_step4_assignable (cur tgt res : SelTy)
    (h : lcaStepFuel 4 cur tgt = some res) :
    res.isAssignableFrom cur = true ∧ res.isAssignableFrom tgt = true := by
  cases cur <;> cases tgt <;> cases res <;>
    simp_all [lcaStepFuel, SelTy.isAssignableFrom, SelTy.baseType]

/-- Regression proof for `:is(IFoo), Button, TextBox`: because `IFoo` has no common base with
    `TextBox`, fixed `commonTargetType` returns `none` (never erroneously resetting to `TextBox`!). -/
theorem or_selector_lca_interface_mismatch_absorbs_none :
    commonTargetType [some .iFoo, some .textBox, some .button] = none ∧
    commonTargetType [some .button, some .textBox] = some .control := by
  decide

private theorem sel_ty_assign_trans (a b c : SelTy)
    (hab : a.isAssignableFrom b = true) (hbc : b.isAssignableFrom c = true) :
    a.isAssignableFrom c = true := by
  cases a <;> cases b <;> cases c <;> simp_all [SelTy.isAssignableFrom]

private theorem common_target_aux_upper_bound (cur res : SelTy) (xs : List (Option SelTy))
    (h : commonTargetTypeAux cur xs = some res) :
    res.isAssignableFrom cur = true ∧
    ∀ t, some t ∈ xs → res.isAssignableFrom t = true := by
  induction xs generalizing cur with
  | nil =>
    cases h
    refine ⟨by cases res <;> rfl, fun t ht => by cases ht⟩
  | cons ox rest ih =>
    cases ox with
    | none => simp [commonTargetTypeAux] at h
    | some tgt =>
      unfold commonTargetTypeAux at h
      cases hlca : lcaStepFuel 4 cur tgt with
      | none => rw [hlca] at h; cases h
      | some lca =>
        rw [hlca] at h
        have hstep := lca_step4_assignable cur tgt lca hlca
        have ⟨hrlca, hrest⟩ := ih lca h
        refine ⟨sel_ty_assign_trans res lca cur hrlca hstep.1, ?_⟩
        intro t ht
        simp only [List.mem_cons] at ht
        rcases ht with heq | hmem
        · cases heq
          exact sel_ty_assign_trans res lca tgt hrlca hstep.2
        · exact hrest t hmem

/-- **LCA Upper-Bound Soundness Theorem**: whenever `commonTargetType xs = some res`,
    every alternative's target type is assignable to `res`. -/
theorem common_target_type_is_upper_bound (xs : List (Option SelTy)) (res : SelTy)
    (h : commonTargetType xs = some res) :
    ∀ t, some t ∈ xs → res.isAssignableFrom t = true := by
  cases xs with
  | nil => cases h
  | cons ox rest =>
    cases ox with
    | none => cases h
    | some first =>
      have ⟨hfirst, hrest⟩ := common_target_aux_upper_bound first res rest h
      intro t ht
      simp only [List.mem_cons] at ht
      rcases ht with heq | hmem
      · cases heq; exact hfirst
      · exact hrest t hmem

/-- `ControlTemplatePriorityTransformer` safe 2-arg setter matching
    (`ferro_xaml_il_control_template_priority_transformer.rs:62-70`). -/
def PRIORITY_TYPE_ID : Nat := 99

def matchesPrioritySetter (params : List Nat) (origParam0 : Nat) : Bool :=
  match params with
  | [p0, p1] => (p0 == PRIORITY_TYPE_ID) && (p1 == origParam0)
  | _ => false

theorem control_template_priority_rejects_unary_priority_setter (orig : Nat) :
    matchesPrioritySetter [PRIORITY_TYPE_ID] orig = false ∧
    matchesPrioritySetter [PRIORITY_TYPE_ID, orig] orig = true := by
  simp [matchesPrioritySetter]

/-- Binding source mutual exclusion (`ferro_xaml_il_binding_path_parser.rs:275-293`):
    at most one of `ElementName`, `Source`, or `RelativeSource` may be set. -/
def bindingSourceCount (hasElem hasSource hasRel : Bool) : Nat :=
  (if hasElem then 1 else 0) + (if hasSource then 1 else 0) + (if hasRel then 1 else 0)

def bindingSourcesValid (hasElem hasSource hasRel : Bool) : Bool :=
  !(hasSource && hasElem) && !(hasRel && (hasElem || hasSource))

theorem binding_source_exclusivity_iff_at_most_one (e s r : Bool) :
    bindingSourcesValid e s r = true ↔ bindingSourceCount e s r ≤ 1 := by
  cases e <;> cases s <;> cases r <;> decide

/-- `RelativeSource` 1-based `AncestorLevel` lowering (`ferro_xaml_il_binding_path_parser.rs:313-324`). -/
def ancestorLevelZeroBased (level : Nat) : Nat := level - 1

theorem ancestor_level_one_based_to_zero_based (k : Nat) (hk : 1 ≤ k) :
    ancestorLevelZeroBased k + 1 = k := by
  unfold ancestorLevelZeroBased
  omega

/-- `get_best_command_method` overload selection (`xaml_il_binding_path_helper.rs:866-935`):
    `1-arg(Object)` wins unconditionally; otherwise unique `1-arg` > `0-arg`;
    `≥ 2` distinct non-Object `1-arg` overloads produce an ambiguity error. -/
inductive CmdCand where
  | zeroArg (id : Nat)
  | oneArgObject (id : Nat)
  | oneArgTyped (id : Nat)
  deriving Repr, DecidableEq

inductive CmdPick where
  | picked (id : Nat)
  | ambiguous
  | notFound
  deriving Repr, DecidableEq

def selectCommandMethod (cands : List CmdCand) : CmdPick :=
  let obj1 := cands.filterMap (fun c => match c with | .oneArgObject id => some id | _ => none)
  match obj1 with
  | id :: _ => .picked id
  | [] =>
    let typed1 := cands.filterMap (fun c => match c with | .oneArgTyped id => some id | _ => none)
    match typed1 with
    | [id] => .picked id
    | _ :: _ :: _ => .ambiguous
    | [] =>
      let zero := cands.filterMap (fun c => match c with | .zeroArg id => some id | _ => none)
      match zero with
      | id :: _ => .picked id
      | [] => .notFound

theorem command_overload_object_beats_typed_and_zero (idObj idTyped idZero : Nat) :
    selectCommandMethod [.zeroArg idZero, .oneArgTyped idTyped, .oneArgObject idObj] = .picked idObj := by
  simp [selectCommandMethod]

theorem command_overload_two_typed_is_ambiguous (id1 id2 idZero : Nat) :
    selectCommandMethod [.zeroArg idZero, .oneArgTyped id1, .oneArgTyped id2] = .ambiguous := by
  simp [selectCommandMethod]

/-- `{x:Bind}` path step invariants (`transformers/x_bind_path.rs` & `x_bind.rs:1339-1384`):
    function calls are permitted only at the leaf, and `TwoWay` requires a writable leaf
    or an explicit `BindBack` callback. -/
inductive XBindStep where
  | prop (writable : Bool)
  | indexer (writable : Bool)
  | typeCast
  | funcCall
  deriving Repr, DecidableEq

def xbindPathWellFormed : List XBindStep → Bool
  | [] => true
  | [.funcCall] => true
  | .funcCall :: _ :: _ => false
  | _ :: rest => xbindPathWellFormed rest

def xbindTwoWayAllowed (path : List XBindStep) (hasBindBack : Bool) : Bool :=
  if hasBindBack then true
  else match path.getLast? with
  | some (.prop true) | some (.indexer true) => true
  | _ => false

theorem xbind_non_leaf_function_rejected (next : XBindStep) (rest : List XBindStep) :
    xbindPathWellFormed (.funcCall :: next :: rest) = false := rfl

private theorem get_last_opt_append_singleton {α : Type} (xs : List α) (x : α) :
    (xs ++ [x]).getLast? = some x := by
  induction xs with
  | nil => rfl
  | cons y ys ih =>
    simp only [List.cons_append, List.getLast?_cons]
    cases h : ys ++ [x] with
    | nil =>
      have hlen : (ys ++ [x]).length = 0 := by rw [h]; rfl
      simp at hlen
    | cons z zs =>
      rw [← h, ih]
      rfl

theorem xbind_twoway_requires_writable_or_bindback (pre : List XBindStep) :
    xbindTwoWayAllowed (pre ++ [.prop false]) false = false ∧
    xbindTwoWayAllowed (pre ++ [.funcCall]) false = false ∧
    xbindTwoWayAllowed (pre ++ [.funcCall]) true = true := by
  simp [xbindTwoWayAllowed, get_last_opt_append_singleton]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.SelectorsAndBindings
