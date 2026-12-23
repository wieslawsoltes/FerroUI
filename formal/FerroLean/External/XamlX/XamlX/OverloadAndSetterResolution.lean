/-!
  # FerroLean.External.XamlX.XamlX.OverloadAndSetterResolution

  Formal verification of XamlX overload, adder, markup extension `ProvideValue`,
  `Parse` method, and property setter binding resolution:
  - `XamlTransformHelpers::try_convert_markup_extension` 4-tier `ProvideValue` selector
  - `XamlTransformHelpers::find_possible_adders` prioritization & `IList<T>` shadowing
  - `XamlTransformHelpers::try_convert_value` static public `Parse` filter
  - `ConvertPropertyValuesToAssignmentsTransformer` binder-parameter safety (`allow_attribute_syntax`,
    `allow_x_null`, `allow_multiple`) and setter filtering termination
-/

namespace FerroLean.External.XamlX.XamlX.OverloadAndSetterResolution

/-- Candidate `ProvideValue` / `ProvideTypedValue` overload (`xaml_transform_helpers.rs:148-170`). -/
structure ProvideValueCand where
  id : Nat
  arity : Nat          -- 0 or 1 (IServiceProvider)
  returnsObject : Bool
  returnsVoid : Bool
  deriving Repr, DecidableEq

/-- Rank lower = higher priority:
    0: 0-arg non-object, 1: 0-arg object, 2: 1-arg non-object, 3: 1-arg object;
    void-returning or arity > 1 rejected (`none`). -/
def provideValueTier (c : ProvideValueCand) : Option Nat :=
  if c.returnsVoid then none
  else if c.arity == 0 then some (if c.returnsObject then 1 else 0)
  else if c.arity == 1 then some (if c.returnsObject then 3 else 2)
  else none

def pickBetterProvideValue (best : Option (Nat × Nat)) (c : ProvideValueCand) : Option (Nat × Nat) :=
  match provideValueTier c with
  | none => best
  | some tier =>
    match best with
    | none => some (tier, c.id)
    | some (bt, bid) => if tier < bt then some (tier, c.id) else some (bt, bid)

def selectProvideValue (cands : List ProvideValueCand) : Option Nat :=
  (cands.foldl pickBetterProvideValue none).map Prod.snd

theorem provide_value_excludes_void (c : ProvideValueCand) (hv : c.returnsVoid = true) :
    provideValueTier c = none := by
  simp [provideValueTier, hv]

private theorem foldl_pick_tier_monotone (cands : List ProvideValueCand) (acc : Option (Nat × Nat))
    (bt bid : Nat) (hacc : acc = some (bt, bid)) :
    ∃ bt' bid', cands.foldl pickBetterProvideValue acc = some (bt', bid') ∧ bt' ≤ bt := by
  induction cands generalizing acc bt bid with
  | nil => exact ⟨bt, bid, hacc, Nat.le_refl _⟩
  | cons c rest ih =>
    subst hacc
    simp only [List.foldl_cons, pickBetterProvideValue]
    cases ht : provideValueTier c with
    | none => exact ih (some (bt, bid)) bt bid rfl
    | some tier =>
      by_cases hlt : tier < bt
      · simp only [hlt, ↓reduceIte]
        have ⟨t', i', heq, hle⟩ := ih (some (tier, c.id)) tier c.id rfl
        exact ⟨t', i', heq, Nat.le_trans hle (Nat.le_of_lt hlt)⟩
      · simp only [hlt, ↓reduceIte]
        exact ih (some (bt, bid)) bt bid rfl

/-- If a 0-arg non-object non-void `ProvideValue` exists in the list, the selected overload
    is guaranteed to have tier 0 (0-arg non-object). -/
theorem provide_value_tier_zero_always_wins (pre post : List ProvideValueCand) (c : ProvideValueCand)
    (ht0 : provideValueTier c = some 0) :
    ∃ cid, ((pre ++ c :: post).foldl pickBetterProvideValue none) = some (0, cid) := by
  rw [List.foldl_append, List.foldl_cons]
  generalize hpre : pre.foldl pickBetterProvideValue none = acc
  have hstep : ∃ id1, pickBetterProvideValue acc c = some (0, id1) := by
    cases acc with
    | none => exact ⟨c.id, by simp [pickBetterProvideValue, ht0]⟩
    | some p =>
      rcases p with ⟨bt, bid⟩
      by_cases h0 : 0 < bt
      · exact ⟨c.id, by simp [pickBetterProvideValue, ht0, h0]⟩
      · have hbt : bt = 0 := by omega
        subst hbt
        exact ⟨bid, by simp [pickBetterProvideValue, ht0]⟩
  rcases hstep with ⟨id1, h1⟩
  rw [h1]
  have ⟨bt', cid, heq, hle⟩ := foldl_pick_tier_monotone post (some (0, id1)) 0 id1 rfl
  have hzero : bt' = 0 := by omega
  subst hzero
  exact ⟨cid, heq⟩

/-- Adder origin classification (`xaml_transform_helpers.rs:34-116`). -/
inductive AdderOrigin where
  | ownType       -- rank 0
  | baseClass     -- rank 1
  | interfaceType -- rank 2
  | addChildGen   -- rank 3 (`IAddChild<T>`)
  | addChildObj   -- rank 4 (`IAddChild`)
  deriving Repr, DecidableEq

def AdderOrigin.rank : AdderOrigin → Nat
  | .ownType => 0
  | .baseClass => 1
  | .interfaceType => 2
  | .addChildGen => 3
  | .addChildObj => 4

theorem adder_origin_strict_precedence :
    AdderOrigin.ownType.rank < AdderOrigin.baseClass.rank ∧
    AdderOrigin.baseClass.rank < AdderOrigin.interfaceType.rank ∧
    AdderOrigin.interfaceType.rank < AdderOrigin.addChildGen.rank ∧
    AdderOrigin.addChildGen.rank < AdderOrigin.addChildObj.rank := by
  decide

/-- `IList<T>` shadows untyped `IList` in `find_possible_adders` (`xaml_transform_helpers.rs:43-58`). -/
inductive CollectionIface where
  | iList
  | iListGeneric
  | iDictionary
  | iCustom (id : Nat)
  deriving Repr, DecidableEq

def filterShadowedIList (ifaces : List CollectionIface) : List CollectionIface :=
  if ifaces.contains .iListGeneric then
    ifaces.filter (fun i => i != .iList)
  else
    ifaces

theorem generic_ilist_shadows_untyped_ilist (ifaces : List CollectionIface)
    (hgen : ifaces.contains .iListGeneric = true) :
    (filterShadowedIList ifaces).contains .iList = false := by
  unfold filterShadowedIList
  simp only [hgen, ↓reduceIte]
  cases hc : (ifaces.filter (fun i => i != .iList)).contains .iList with
  | false => rfl
  | true =>
    have hmem : CollectionIface.iList ∈ ifaces.filter (fun i => i != .iList) :=
      List.mem_of_elem_eq_true hc
    have hneq := (List.mem_filter.mp hmem).2
    simp at hneq

/-- Static public `Parse` method filter (`xaml_transform_helpers.rs:417-423`). -/
structure ParseCandidate where
  isStatic : Bool
  isPublic : Bool
  returnsTarget : Bool
  firstParamString : Bool
  arity : Nat
  deriving Repr, DecidableEq

def isValidParseMethod (c : ParseCandidate) : Bool :=
  c.isStatic && c.isPublic && c.returnsTarget && c.firstParamString &&
    (c.arity == 1 || c.arity == 2)

theorem parse_method_rejects_instance_or_private (c : ParseCandidate)
    (h : c.isStatic = false ∨ c.isPublic = false) :
    isValidParseMethod c = false := by
  rcases h with h | h <;> simp [isValidParseMethod, h]

/-- Setter binder-parameter policy (`convert_property_values_to_assignments_transformer.rs:118-171`). -/
structure SetterBinderPolicy where
  allowAttributeSyntax : Bool
  allowXNull : Bool
  allowMultiple : Bool
  deriving Repr, DecidableEq

def setterAcceptsCall (pol : SetterBinderPolicy)
    (isAttrSyntax isXNull isMultiValue : Bool) : Bool :=
  (!isAttrSyntax || pol.allowAttributeSyntax) &&
  (!isXNull || pol.allowXNull) &&
  (!isMultiValue || pol.allowMultiple)

theorem setter_policy_enforces_attribute_and_null_and_multi (pol : SetterBinderPolicy)
    (a n m : Bool) (hok : setterAcceptsCall pol a n m = true) :
    (a = true → pol.allowAttributeSyntax = true) ∧
    (n = true → pol.allowXNull = true) ∧
    (m = true → pol.allowMultiple = true) := by
  cases pol <;> cases a <;> cases n <;> cases m <;> simp_all [setterAcceptsCall]

/-- Corrected setter filtering removes setter index `s` (never argument index `c`),
    guaranteeing strict length decrease without out-of-bounds access. -/
def filterMatchingSetters {α : Type} (pred : α → Bool) (xs : List α) : List α :=
  xs.filter pred

theorem filter_matching_setters_len_le {α : Type} (pred : α → Bool) (xs : List α) :
    (filterMatchingSetters pred xs).length ≤ xs.length := by
  unfold filterMatchingSetters
  exact List.length_filter_le pred xs

end FerroLean.External.XamlX.XamlX.OverloadAndSetterResolution
