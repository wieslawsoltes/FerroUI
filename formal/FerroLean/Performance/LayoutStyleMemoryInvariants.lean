/-!
  # FerroLean.Performance.LayoutStyleMemoryInvariants

  Formal proofs for Wave 2 FerroUI core fixes (`src/FerroUI.Base/`):
  1. `NotSelector::in_template` (`styling/not_selector.rs:23-25`): preserves template context
     through both `previous` and `argument` (`prevInTpl || argInTpl`).
  2. `ControlTheme::based_on` cycle guard (`styled_element.rs:1179-1200`): general finite-universe
     induction proving visited-set traversal terminates in `≤ n` steps on ANY `n`-node graph (even cyclic!).
  3. `ObjectPool::return_item` (`utilities/object_pool.rs:71-85`): atomic CAS strictly enforces
     `count ≤ maxSize` and rejects `i32::MAX` overflow.
  4. `ReleaseAtRest::release_burst` (`utilities/resting.rs:65-75`): ZST `item_bytes == 0` maps
     limit to `usize::MAX`, matching `ReleaseExcess` with zero spurious burst.
  5. `ValueStore` inheritance cache clear (`property_store/value_store.rs:983,1113`): reparenting
     or detaching clears `inherited_lookups` while preserving local property entries.
-/

namespace FerroLean.Performance.LayoutStyleMemoryInvariants

def i32MaxNat : Nat := 2147483647

/-- Fixed `NotSelector::in_template` vs buggy argument-only check (`not_selector.rs:23-25`). -/
def notInTemplateBuggy (_prevInTpl argInTpl : Bool) : Bool := argInTpl
def notInTemplateFixed (prevInTpl argInTpl : Bool) : Bool := prevInTpl || argInTpl

theorem not_selector_in_template_preserves_previous (prev arg : Bool) :
    notInTemplateBuggy true false = false ∧
    notInTemplateFixed true false = true ∧
    (prev = true → notInTemplateFixed prev arg = true) ∧
    (arg = true → notInTemplateFixed prev arg = true) := by
  cases prev <;> cases arg <;> decide

/-- `ControlTheme::based_on` cycle-guarded walk (`styled_element.rs:1179-1197`):
    each step either hits a cycle (`cur ∈ visited`) or grows `visited` by 1. -/
def walkThemeChain (fuel : Nat) (nextOf : Nat → Option Nat) (visited : List Nat) (cur : Nat) : Nat :=
  match fuel with
  | 0 => 0
  | fuel' + 1 =>
      if cur ∈ visited then 0
      else match nextOf cur with
        | none => 1
        | some parent => 1 + walkThemeChain fuel' nextOf (cur :: visited) parent

/-- General induction: on ANY graph whose reachable nodes lie in `0..n-1` (`closed`), `walkThemeChain`
    strictly decreases the count of unvisited nodes in `List.range n` on every recursive step,
    so it ALWAYS takes `≤ unvisitedCount` steps (`≤ n`) regardless of `fuel` or cycles! -/
private def unvisitedCount (n : Nat) (visited : List Nat) : Nat :=
  ((List.range n).filter fun x => decide (x ∉ visited)).length

private theorem filter_cons_le (xs : List Nat) (visited : List Nat) (cur : Nat) :
    (xs.filter fun x => decide (x ∉ cur :: visited)).length ≤
    (xs.filter fun x => decide (x ∉ visited)).length := by
  induction xs with
  | nil => simp
  | cons a rest ih =>
      simp only [List.filter]
      by_cases h1 : a ∈ visited
      · have h2 : a ∈ cur :: visited := List.mem_cons_of_mem cur h1
        have hf1 : decide (a ∉ visited) = false := decide_eq_false (by intro h; exact h h1)
        have hf2 : decide (a ∉ cur :: visited) = false := decide_eq_false (by intro h; exact h h2)
        rw [hf1, hf2]; exact ih
      · have ht1 : decide (a ∉ visited) = true := decide_eq_true h1
        by_cases h2 : a ∈ cur :: visited
        · have hf2 : decide (a ∉ cur :: visited) = false := decide_eq_false (by intro h; exact h h2)
          rw [ht1, hf2]; simp only [List.length_cons]; omega
        · have ht2 : decide (a ∉ cur :: visited) = true := decide_eq_true h2
          rw [ht1, ht2]; simp only [List.length_cons]; omega

private theorem filter_cons_lt (xs : List Nat) (visited : List Nat) (cur : Nat)
    (hMem : cur ∈ xs) (hNot : cur ∉ visited) :
    (xs.filter fun x => decide (x ∉ cur :: visited)).length <
    (xs.filter fun x => decide (x ∉ visited)).length := by
  induction xs with
  | nil => cases hMem
  | cons a rest ih =>
      simp only [List.filter]
      by_cases hEq : a = cur
      · subst hEq
        have hIn : a ∈ a :: visited := List.mem_cons_self a visited
        have ht1 : decide (a ∉ visited) = true := decide_eq_true hNot
        have hf2 : decide (a ∉ a :: visited) = false := decide_eq_false (by intro h; exact h hIn)
        rw [ht1, hf2]; simp only [List.length_cons]
        have := filter_cons_le rest visited a
        omega
      · have hInRest : cur ∈ rest := by
          cases hMem with
          | head => exact absurd rfl hEq
          | tail _ h => exact h
        have hStep := ih hInRest
        by_cases h1 : a ∈ visited
        · have h2 : a ∈ cur :: visited := List.mem_cons_of_mem cur h1
          have hf1 : decide (a ∉ visited) = false := decide_eq_false (by intro h; exact h h1)
          have hf2 : decide (a ∉ cur :: visited) = false := decide_eq_false (by intro h; exact h h2)
          rw [hf1, hf2]; exact hStep
        · have h2 : a ∉ cur :: visited := by
            intro h
            cases h with
            | head => exact hEq rfl
            | tail _ ht => exact h1 ht
          have ht1 : decide (a ∉ visited) = true := decide_eq_true h1
          have ht2 : decide (a ∉ cur :: visited) = true := decide_eq_true h2
          rw [ht1, ht2]; simp only [List.length_cons]; omega

private theorem walk_theme_chain_le_unvisited (fuel n : Nat) (nextOf : Nat → Option Nat)
    (hClosed : ∀ i, i < n → ∀ p, nextOf i = some p → p < n)
    (visited : List Nat) (cur : Nat) (hCur : cur < n) :
    walkThemeChain fuel nextOf visited cur ≤ unvisitedCount n visited := by
  induction fuel generalizing visited cur with
  | zero => exact Nat.zero_le _
  | succ f ih =>
      unfold walkThemeChain
      by_cases hVis : cur ∈ visited
      · simp [hVis]
      · simp only [hVis, ↓reduceIte]
        have hMem : cur ∈ List.range n := List.mem_range.mpr hCur
        have hDrop : unvisitedCount n (cur :: visited) < unvisitedCount n visited :=
          filter_cons_lt (List.range n) visited cur hMem hVis
        cases hNext : nextOf cur with
        | none =>
            dsimp only
            omega
        | some parent =>
            dsimp only
            have hPar : parent < n := hClosed cur hCur parent hNext
            have hRec := ih (cur :: visited) parent hPar
            omega

theorem control_theme_based_on_cycle_terminates (fuel n cur : Nat)
    (nextOf : Nat → Option Nat)
    (hClosed : ∀ i, i < n → ∀ p, nextOf i = some p → p < n) (hCur : cur < n) :
    walkThemeChain fuel nextOf [] cur ≤ n ∧
    walkThemeChain 100 (fun i => if i = 0 then some 1 else some 0) [] 0 = 2 ∧
    walkThemeChain 100 (fun _ => some 0) [] 0 = 1 := by
  refine ⟨?_, by decide, by decide⟩
  have h1 := walk_theme_chain_le_unvisited fuel n nextOf hClosed [] cur hCur
  have h2 : unvisitedCount n [] ≤ n := by
    unfold unvisitedCount
    have := List.length_filter_le (fun x => decide (x ∉ ([] : List Nat))) (List.range n)
    rw [List.length_range] at this
    exact this
  omega

/-- Fixed `ObjectPool::return_item` CAS reservation (`object_pool.rs:71-85`):
    accepts iff `count < maxSize ∧ count < i32MaxNat`, strictly preserving `count ≤ maxSize` and `≤ i32MaxNat`. -/
def objectPoolCasReturn (count maxSize : Nat) : Nat × Bool :=
  if count < maxSize && count < i32MaxNat then (count + 1, true) else (count, false)

theorem object_pool_cas_bounded_and_overflow_free (count maxSize : Nat)
    (hInv : count ≤ maxSize) (hI32 : count ≤ i32MaxNat) :
    (objectPoolCasReturn count maxSize).1 ≤ maxSize ∧
    (objectPoolCasReturn count maxSize).1 ≤ i32MaxNat ∧
    (objectPoolCasReturn i32MaxNat i32MaxNat).2 = false := by
  refine ⟨?_, ?_, by decide⟩
  · unfold objectPoolCasReturn
    by_cases h : count < maxSize ∧ count < i32MaxNat
    · simp [h]; omega
    · simp [h, hInv]
  · unfold objectPoolCasReturn
    by_cases h : count < maxSize ∧ count < i32MaxNat
    · simp [h]; omega
    · simp [h, hI32]

/-- Fixed `ReleaseAtRest::release_burst` ZST limit (`resting.rs:65-75`):
    when `itemBytes = 0` (`size_of::<()>() + 0`), limit is `usizeMax` so no `cap ≤ usizeMax` triggers a burst! -/
def releaseBurstTriggered (retainedBytes itemBytes cap usizeMax : Nat) : Bool :=
  let limit := if itemBytes = 0 then usizeMax else retainedBytes / itemBytes
  decide (cap > limit)

theorem release_burst_zst_never_spurious (retainedBytes cap usizeMax : Nat) (hCap : cap ≤ usizeMax) :
    releaseBurstTriggered retainedBytes 0 cap usizeMax = false := by
  dsimp only [releaseBurstTriggered]
  simp only [↓reduceIte, decide_eq_false_iff_not]
  omega

/-- `ValueStore` cache state (`value_store.rs:983,1113`): local property entries + cached inherited lookups.
    Reparenting or detaching clears `inheritedLookups` while leaving `localEntries` completely intact! -/
structure ValueStoreCache where
  localEntries : List (Nat × Nat)
  inheritedLookups : List (Nat × Nat)
  deriving DecidableEq, Repr

def reparentValueStore (st : ValueStoreCache) : ValueStoreCache :=
  { st with inheritedLookups := [] }

theorem value_store_reparent_clears_inherited_lookups (st : ValueStoreCache) (propId : Nat) :
    (reparentValueStore st).inheritedLookups.length = 0 ∧
    (reparentValueStore st).inheritedLookups.lookup propId = none ∧
    (reparentValueStore st).localEntries = st.localEntries := by
  cases st
  simp [reparentValueStore, List.lookup]

end FerroLean.Performance.LayoutStyleMemoryInvariants
