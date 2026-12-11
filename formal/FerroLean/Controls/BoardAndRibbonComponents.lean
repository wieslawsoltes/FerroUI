/-!
  # FerroLean.Controls.BoardAndRibbonComponents

  Formal verification of FerroUI's published component crates and embedded XamlX compiler:
  - `components/FerroBoard/src/FerroBoard.Core`: pinned-first clipboard history partition &
    non-negative limit guard (`clipboard/clipboard_history.rs`).
  - `components/FerroBoard/src/FerroBoard.Core.Ferro` & `FerroBoard.Controls`: monotonic
    callback token freshness (`callback_tokens.rs`) & candidate bar selection clamping.
  - `components/FerroRibbon/src/FerroRibbon.Core`: prefix-free KeyTip assignment and
    single-character budget bounds (`keytips/ribbon_key_tip_assigner.rs`), plus monotone
    adaptive layout width reduction & collapse gating (`layout/ribbon_adaptive_layout.rs`).
  - `components/FerroRibbon/src/FerroRibbon` & `FerroRibbon.Platform`: non-reentrant
    command execution lock (`commands/async_executor.rs`) & collation order determinism.
  - `external/XamlX/src/XamlX`: lexical XML namespace scope shadowing, empty-child sharing,
    flattened `aliases()` equivalence to `lookup`, and deduplicated `load_conditions()`
    (`ast/namespace_scope.rs`).
-/

namespace FerroLean.Controls

-- ============================================================================
-- 1. `FerroBoard.Core`: ClipboardHistory pinned-first partition & limit guard
-- ============================================================================

structure ClipEntry where
  id     : Nat
  pinned : Bool
  deriving Repr, DecidableEq

/-- Exact model of `ClipboardHistory::items()` (`clipboard_history.rs:154-159`). -/
def clipboardPartitionPinned (items : List ClipEntry) : List ClipEntry :=
  items.filter (·.pinned) ++ items.filter (fun i => !i.pinned)

private theorem length_filter_add_neg {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).length + (xs.filter (fun x => !p x)).length = xs.length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    cases h : p x <;> simp [List.filter, h] <;> omega

theorem clipboard_partition_preserves_length (items : List ClipEntry) :
    (clipboardPartitionPinned items).length = items.length := by
  unfold clipboardPartitionPinned
  rw [List.length_append]
  exact length_filter_add_neg (·.pinned) items

theorem clipboard_partition_pinned_precede_unpinned (items : List ClipEntry) :
    (items.filter (·.pinned)).all (·.pinned) = true ∧
    (items.filter (fun i => !i.pinned)).all (fun i => !i.pinned) = true := by
  constructor
  · induction items with
    | nil => rfl
    | cons x xs ih =>
      cases h : x.pinned <;> simp [List.filter, h, ih]
  · induction items with
    | nil => rfl
    | cons x xs ih =>
      cases h : x.pinned <;> simp [List.filter, h, ih]

/-- Non-negative clipboard history `max_items` validation (`ClipboardError::LimitIndex`). -/
def clipboardValidateLimit (maxItems : Int) : Bool :=
  decide (0 ≤ maxItems)

theorem clipboard_limit_nonneg_guard (maxItems : Int) :
    clipboardValidateLimit maxItems = true ↔ 0 ≤ maxItems := by
  unfold clipboardValidateLimit
  simp

-- ============================================================================
-- 2. `FerroBoard.Core.Ferro` & `FerroBoard.Controls`: Tokens & Candidate Index
-- ============================================================================

structure TokenRegistry where
  nextId : Nat
  active : List Nat
  deriving Repr, DecidableEq

def TokenRegistry.wellFormed (r : TokenRegistry) : Prop :=
  ∀ t ∈ r.active, t < r.nextId

def allocCallbackToken (r : TokenRegistry) : Nat × TokenRegistry :=
  (r.nextId, { nextId := r.nextId + 1, active := r.nextId :: r.active })

theorem callback_token_alloc_fresh_and_wf (r : TokenRegistry) (hwf : r.wellFormed) :
    let (tok, r') := allocCallbackToken r
    tok ∉ r.active ∧ r'.wellFormed := by
  refine ⟨?_, ?_⟩
  · intro hmem
    have hlt := hwf r.nextId hmem
    omega
  · intro t ht
    simp only [allocCallbackToken, List.mem_cons] at ht
    dsimp only [allocCallbackToken]
    rcases ht with rfl | hmem
    · omega
    · have hlt := hwf t hmem
      omega

/-- Clamps a candidate index into `[0, count - 1]` when `count > 0`. -/
def clampCandidateIndex (idx count : Nat) : Option Nat :=
  if count == 0 then none
  else some (min idx (count - 1))

theorem candidate_index_clamp_in_bounds (idx count res : Nat)
    (h : clampCandidateIndex idx count = some res) :
    res < count := by
  unfold clampCandidateIndex at h
  cases count with
  | zero => simp at h
  | succ n =>
    simp only [beq_iff_eq, Nat.succ_ne_zero, ↓reduceIte, Option.some.injEq] at h
    omega

-- ============================================================================
-- 3. `FerroRibbon.Core`: Prefix-Free KeyTip Assigner & Single-Char Budget
-- ============================================================================

/-- List prefix test modeling `as_utf16().starts_with(...)` (`ribbon_key_tip_assigner.rs:94-96`). -/
def listStartsWith : List Nat → List Nat → Bool
  | _, [] => true
  | [], _ :: _ => false
  | x :: xs, y :: ys => (x == y) && listStartsWith xs ys

def tipsCompatible (a b : List Nat) : Bool :=
  !(listStartsWith a b || listStartsWith b a)

theorem listStartsWith_refl (xs : List Nat) : listStartsWith xs xs = true := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [listStartsWith, ih]

theorem tipsCompatible_symm (a b : List Nat) :
    tipsCompatible a b = tipsCompatible b a := by
  unfold tipsCompatible
  rw [Bool.or_comm]

theorem tipsCompatible_irrefl (a : List Nat) :
    tipsCompatible a a = false := by
  unfold tipsCompatible
  simp [listStartsWith_refl]

theorem tipsCompatible_implies_ne (a b : List Nat) (h : tipsCompatible a b = true) :
    a ≠ b := by
  intro heq
  subst heq
  rw [tipsCompatible_irrefl] at h
  contradiction

/-- Prefix-free set invariant for assigned Ribbon KeyTips. -/
def keyTipsPrefixFree (tips : List (List Nat)) : Prop :=
  tips.Pairwise (fun a b => tipsCompatible a b = true)

def keyTipAvailable (used : List (List Nat)) (tip : List Nat) : Bool :=
  used.all (fun e => tipsCompatible e tip)

theorem keytip_add_preserves_prefix_free (used : List (List Nat)) (tip : List Nat)
    (hpf : keyTipsPrefixFree used)
    (havail : keyTipAvailable used tip = true) :
    keyTipsPrefixFree (tip :: used) ∧ (tip :: used).Pairwise (· ≠ ·) := by
  have hall : ∀ e ∈ used, tipsCompatible tip e = true := by
    intro e he
    rw [tipsCompatible_symm]
    unfold keyTipAvailable at havail
    rw [List.all_eq_true] at havail
    exact havail e he
  have hpf' : keyTipsPrefixFree (tip :: used) :=
    List.Pairwise.cons hall hpf
  refine ⟨hpf', ?_⟩
  exact List.Pairwise.imp (fun {a b} h => tipsCompatible_implies_ne a b h) hpf'

/-- Single-character KeyTip budget formula (`ribbon_key_tip_assigner.rs:127-131`). -/
def singleCharKeyTipBudget (pending free prefixes : Int) : Int :=
  if pending ≤ free then
    if pending < 0 then 0 else pending
  else
    let raw := (36 * prefixes - pending) / 35
    if raw < 0 then 0 else if free < raw then free else raw

theorem keytip_single_budget_bounded (pending free prefixes : Int) (hfree : 0 ≤ free) :
    0 ≤ singleCharKeyTipBudget pending free prefixes ∧
    singleCharKeyTipBudget pending free prefixes ≤ free := by
  unfold singleCharKeyTipBudget
  split
  · split <;> omega
  · dsimp only
    split
    · omega
    · split <;> omega

theorem keytip_single_budget_exact_when_fits (pending free prefixes : Int)
    (hnonneg : 0 ≤ pending) (hfit : pending ≤ free) :
    singleCharKeyTipBudget pending free prefixes = pending := by
  unfold singleCharKeyTipBudget
  have hnot : ¬(pending < 0) := by omega
  simp [hfit, hnot]

-- ============================================================================
-- 4. `FerroRibbon.Core`: Adaptive Layout Monotone Width Reduction
-- ============================================================================

inductive RibbonGroupState
  | large
  | medium
  | small
  | collapsed
  deriving Repr, DecidableEq

/-- Single adaptive layout reduction step (`ribbon_adaptive_layout.rs:122-139`). -/
def applyRibbonReduction (canCollapse : Bool) (curState target : RibbonGroupState)
    (total curW nextW : Nat) : RibbonGroupState × Nat :=
  if target == .collapsed && !canCollapse then
    (curState, total)
  else if nextW > curW then
    (curState, total)
  else
    (target, total - (curW - nextW))

theorem ribbon_reduction_monotone_width (canCollapse : Bool)
    (curState target : RibbonGroupState) (total curW nextW : Nat) :
    (applyRibbonReduction canCollapse curState target total curW nextW).2 ≤ total := by
  unfold applyRibbonReduction
  split
  · exact Nat.le_refl _
  · split
    · exact Nat.le_refl _
    · omega

theorem ribbon_reduction_respects_no_collapse (curState target : RibbonGroupState)
    (total curW nextW : Nat) (hcur : curState ≠ .collapsed) :
    (applyRibbonReduction false curState target total curW nextW).1 ≠ .collapsed := by
  unfold applyRibbonReduction
  cases target <;> simp [hcur]
  all_goals (split <;> simp [hcur])

-- ============================================================================
-- 5. `FerroRibbon` & `FerroRibbon.Platform`: Command Reentrancy & Collation
-- ============================================================================

/-- Non-reentrant async command execution gate (`commands/async_executor.rs`). -/
def tryEnterCommand (running : Bool) : Bool × Bool :=
  if running then (false, true) else (true, true)

theorem ribbon_reentrancy_mutual_exclusion (running : Bool) :
    (tryEnterCommand running).1 = !running ∧ (tryEnterCommand running).2 = true := by
  cases running <;> exact ⟨rfl, rfl⟩

/-- Deterministic collation comparison on normalized Nat keys (`search_collation.rs`). -/
def compareNormKey (a b : Nat) : Int :=
  if a < b then -1 else if a == b then 0 else 1

theorem ribbon_collation_order_laws (a b : Nat) :
    compareNormKey a a = 0 ∧
    compareNormKey a b = -compareNormKey b a := by
  unfold compareNormKey
  constructor
  · simp
  · by_cases h1 : a < b
    · have h2 : ¬(b < a) := by omega
      have h3 : (b == a) = false := by simp; omega
      simp [h1, h2, h3]
    · by_cases h2 : a = b
      · subst h2; simp
      · have h3 : b < a := by omega
        have h4 : (a == b) = false := by simp [h2]
        simp [h1, h3, h4]

-- ============================================================================
-- 6. `external/XamlX/src/XamlX`: Lexical XamlNamespaceScope Semantics
-- ============================================================================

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

/-- `XamlNamespaceScope::new`: empty declarations reuse parent handle (`namespace_scope.rs:24-36`). -/
def XamlNsScope.extend (parent : Option XamlNsScope) (decls : List (String × String)) : XamlNsScope :=
  match parent with
  | some p => if decls.isEmpty then p else .child p decls none
  | none => .root decls none

/-- Recursive lexical lookup (`namespace_scope.rs:59-64`). -/
def XamlNsScope.lookup : XamlNsScope → String → Option String
  | .root decls _, alias => alistLookup decls alias
  | .child parent decls _, alias =>
    match alistLookup decls alias with
    | some v => some v
    | none => parent.lookup alias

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
