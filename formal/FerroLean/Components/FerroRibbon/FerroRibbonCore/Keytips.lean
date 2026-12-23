/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Keytips
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Keytips

/-- List prefix test modeling `as_utf16().starts_with(...)` (`ribbon_key_tip_assigner.rs:94-96`). -/
def listStartsWith : List Nat → List Nat → Bool
  | _, [] => true
  | [], _ :: _ => false
  | x :: xs, y :: ys => (x == y) && listStartsWith xs ys

def tipsCompatible (a b : List Nat) : Bool :=
  !(listStartsWith a b || listStartsWith b a)

theorem list_starts_with_refl (xs : List Nat) : listStartsWith xs xs = true := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [listStartsWith, ih]

theorem tips_compatible_symm (a b : List Nat) :
    tipsCompatible a b = tipsCompatible b a := by
  unfold tipsCompatible
  rw [Bool.or_comm]

theorem tips_compatible_irrefl (a : List Nat) :
    tipsCompatible a a = false := by
  unfold tipsCompatible
  simp [list_starts_with_refl]

theorem tips_compatible_implies_ne (a b : List Nat) (h : tipsCompatible a b = true) :
    a ≠ b := by
  intro heq
  subst heq
  rw [tips_compatible_irrefl] at h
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
    rw [tips_compatible_symm]
    unfold keyTipAvailable at havail
    rw [List.all_eq_true] at havail
    exact havail e he
  have hpf' : keyTipsPrefixFree (tip :: used) :=
    List.Pairwise.cons hall hpf
  refine ⟨hpf', ?_⟩
  exact List.Pairwise.imp (fun {a b} h => tips_compatible_implies_ne a b h) hpf'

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

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Keytips
