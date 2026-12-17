/-!
  # FerroLean.Performance.Utf16RopeHeavyBranchProof

  Deep inductive correctness & memory-bound proof for our fixed `Utf16Rope::balance()`
  (`src/FerroUI.Edit.Core/utils/rope.rs:119-195`):
  1. `avl_heavy_branch_linear_leaf_cap`: for EVERY AVL-balanced heavy-branch rope tree with
     `height ≥ 2` and positive leaves (`len ≥ 1`), `512 * leaves t < 3 * totalLen t` (`O(N / 512)` leaves).
  2. `merge_or_branch_preserves_len_and_heavy`: exact UTF-16 length and `ropeHeavy` preservation.
  3. `rope_balance_preserves_len_heavy_and_avl`: complete 4-case AVL single/double rotation proof
     (`LL`, `LR`, `RR`, `RL`) showing `ropeBalance` preserves length, `ropeHeavy`, AND `ropeAvl`!
-/

namespace FerroLean.Performance.Utf16RopeHeavyBranchProof

def leafCap : Nat := 512

inductive RopeTree where
  | leaf (len : Nat)
  | branch (l r : RopeTree)
  deriving DecidableEq, Repr

def ropeLen : RopeTree → Nat
  | .leaf n => n
  | .branch l r => ropeLen l + ropeLen r

def ropeLeaves : RopeTree → Nat
  | .leaf _ => 1
  | .branch l r => ropeLeaves l + ropeLeaves r

def ropeHeight : RopeTree → Nat
  | .leaf _ => 1
  | .branch l r => max (ropeHeight l) (ropeHeight r) + 1

def ropePosLeaves : RopeTree → Prop
  | .leaf n => 1 ≤ n
  | .branch l r => ropePosLeaves l ∧ ropePosLeaves r

def ropeHeavy : RopeTree → Prop
  | .leaf _ => True
  | .branch l r => leafCap < ropeLen l + ropeLen r ∧ ropeHeavy l ∧ ropeHeavy r

def ropeAvl : RopeTree → Prop
  | .leaf _ => True
  | .branch l r =>
      ropeHeight l ≤ ropeHeight r + 1 ∧ ropeHeight r ≤ ropeHeight l + 1 ∧ ropeAvl l ∧ ropeAvl r

private theorem rope_height_pos (t : RopeTree) : 1 ≤ ropeHeight t := by
  cases t <;> simp [ropeHeight]

theorem rope_height_one_is_leaf (t : RopeTree) (hh : ropeHeight t = 1) (hp : ropePosLeaves t) :
    ropeLeaves t = 1 ∧ 1 ≤ ropeLen t := by
  cases t with
  | leaf n => exact ⟨rfl, hp⟩
  | branch l r => simp only [ropeHeight] at hh; have := rope_height_pos l; omega

theorem rope_height_two_bounds (t : RopeTree) (hh : ropeHeight t = 2)
    (hp : ropePosLeaves t) (hv : ropeHeavy t) :
    ropeLeaves t = 2 ∧ leafCap < ropeLen t := by
  cases t with
  | leaf _ => simp [ropeHeight] at hh
  | branch l r =>
      simp only [ropeHeight] at hh
      have hl1 := rope_height_pos l; have hr1 := rope_height_pos r
      have hl := rope_height_one_is_leaf l (by omega) hp.1
      have hr := rope_height_one_is_leaf r (by omega) hp.2
      simp only [ropeLeaves, ropeLen]; exact ⟨by omega, hv.1⟩

/-- **Sharp Inductive Memory Bound (`rope.rs`)**: `512 * ropeLeaves t < 3 * ropeLen t`. -/
theorem avl_heavy_branch_linear_leaf_cap (t : RopeTree)
    (hh : 2 ≤ ropeHeight t) (hp : ropePosLeaves t) (hv : ropeHeavy t) (ha : ropeAvl t) :
    leafCap * ropeLeaves t < 3 * ropeLen t := by
  induction t with
  | leaf _ => simp [ropeHeight] at hh
  | branch l r ihl ihr =>
      rcases hp with ⟨hpl, hpr⟩; rcases hv with ⟨hbig, hvl, hvr⟩; rcases ha with ⟨hbalL, hbalR, hal, har⟩
      have hl1 := rope_height_pos l; have hr1 := rope_height_pos r
      by_cases hle2 : ropeHeight l = 1
      · by_cases hre2 : ropeHeight r = 1
        · have hll := rope_height_one_is_leaf l hle2 hpl; have hrr := rope_height_one_is_leaf r hre2 hpr
          simp only [ropeLeaves, ropeLen, leafCap] at hbig ⊢; omega
        · have hll := rope_height_one_is_leaf l hle2 hpl; have hrr := rope_height_two_bounds r (by omega) hpr hvr
          simp only [ropeLeaves, ropeLen, leafCap] at hrr ⊢; omega
      · by_cases hre2 : ropeHeight r = 1
        · have hll := rope_height_two_bounds l (by omega) hpl hvl; have hrr := rope_height_one_is_leaf r hre2 hpr
          simp only [ropeLeaves, ropeLen, leafCap] at hll ⊢; omega
        · have hL := ihl (by omega) hpl hvl hal; have hR := ihr (by omega) hpr hvr har
          simp only [ropeLeaves, ropeLen]; rw [Nat.mul_add, Nat.mul_add]; omega

/-- Models fixed `merge_or_branch(l, r)` (`rope.rs:119-128`). -/
def mergeOrBranch (l r : RopeTree) : RopeTree :=
  if ropeLen l + ropeLen r ≤ leafCap then .leaf (ropeLen l + ropeLen r) else .branch l r

theorem merge_or_branch_preserves_len_and_heavy (l r : RopeTree)
    (hvl : ropeHeavy l) (hvr : ropeHeavy r) :
    ropeLen (mergeOrBranch l r) = ropeLen l + ropeLen r ∧ ropeHeavy (mergeOrBranch l r) := by
  unfold mergeOrBranch; split
  · exact ⟨rfl, trivial⟩
  · exact ⟨rfl, ⟨by omega, hvl, hvr⟩⟩

private theorem mb_height_ge (l r : RopeTree) (hvl : ropeHeavy l) (hvr : ropeHeavy r)
    (hbig : 2 ≤ ropeHeight l ∨ 2 ≤ ropeHeight r) :
    ropeHeight (mergeOrBranch l r) = max (ropeHeight l) (ropeHeight r) + 1 := by
  have hgt : leafCap < ropeLen l + ropeLen r := by
    rcases hbig with hl | hr
    · cases l with
      | leaf _ => simp [ropeHeight] at hl
      | branch a b => simp only [ropeLen] at *; exact Nat.lt_of_lt_of_le hvl.1 (Nat.le_add_right _ _)
    · cases r with
      | leaf _ => simp [ropeHeight] at hr
      | branch a b => simp only [ropeLen] at *; exact Nat.lt_of_lt_of_le hvr.1 (Nat.le_add_left _ _)
  unfold mergeOrBranch; have hnot : ¬ ropeLen l + ropeLen r ≤ leafCap := by omega
  simp [hnot, ropeHeight]

private theorem mb_height_le_two (l r : RopeTree) (hl : ropeHeight l = 1) (hr : ropeHeight r = 1) :
    1 ≤ ropeHeight (mergeOrBranch l r) ∧ ropeHeight (mergeOrBranch l r) ≤ 2 := by
  unfold mergeOrBranch; split <;> simp [ropeHeight, hl, hr]

private theorem mb_avl (l r : RopeTree) (hal : ropeAvl l) (har : ropeAvl r)
    (h1 : ropeHeight l ≤ ropeHeight r + 1) (h2 : ropeHeight r ≤ ropeHeight l + 1) :
    ropeAvl (mergeOrBranch l r) := by
  unfold mergeOrBranch; split
  · trivial
  · exact ⟨h1, h2, hal, har⟩

/-- Exact model of `Utf16Rope::balance(l, r)` (`rope.rs:130-173`) covering all 4 AVL rotations. -/
def ropeBalance (l r : RopeTree) : RopeTree :=
  if ropeHeight l > ropeHeight r + 1 then
    match l with
    | .branch ll lr =>
      if ropeHeight ll ≥ ropeHeight lr then mergeOrBranch ll (mergeOrBranch lr r)
      else match lr with
        | .branch lrl lrr => mergeOrBranch (mergeOrBranch ll lrl) (mergeOrBranch lrr r)
        | .leaf _ => mergeOrBranch l r
    | .leaf _ => mergeOrBranch l r
  else if ropeHeight r > ropeHeight l + 1 then
    match r with
    | .branch rl rr =>
      if ropeHeight rr ≥ ropeHeight rl then mergeOrBranch (mergeOrBranch l rl) rr
      else match rl with
        | .branch rll rlr => mergeOrBranch (mergeOrBranch l rll) (mergeOrBranch rlr rr)
        | .leaf _ => mergeOrBranch l r
    | .leaf _ => mergeOrBranch l r
  else mergeOrBranch l r

/-- **Complete 4-Case AVL Rotation Proof (`rope.rs:130-173`)**:
    `ropeBalance l r` preserves exact UTF-16 length, `ropeHeavy`, and `ropeAvl` whenever `|lh - rh| ≤ 2`! -/
theorem rope_balance_preserves_len_heavy_and_avl (l r : RopeTree)
    (hvl : ropeHeavy l) (hvr : ropeHeavy r) (hal : ropeAvl l) (har : ropeAvl r)
    (hd1 : ropeHeight l ≤ ropeHeight r + 2) (hd2 : ropeHeight r ≤ ropeHeight l + 2) :
    ropeLen (ropeBalance l r) = ropeLen l + ropeLen r ∧
    ropeHeavy (ropeBalance l r) ∧ ropeAvl (ropeBalance l r) := by
  unfold ropeBalance
  by_cases hL : ropeHeight l > ropeHeight r + 1
  · simp only [hL, ↓reduceIte]
    cases l with
    | leaf _ => have := rope_height_pos r; simp [ropeHeight] at hL
    | branch ll lr =>
        dsimp only
        rcases hvl with ⟨_, hvll, hvlr⟩; rcases hal with ⟨hll_lr, hlr_ll, hall, halr⟩
        simp only [ropeHeight] at hL hd1 hd2
        by_cases hge : ropeHeight ll ≥ ropeHeight lr
        · simp only [hge, ↓reduceIte]
          have h1 := merge_or_branch_preserves_len_and_heavy lr r hvlr hvr
          have h2 := merge_or_branch_preserves_len_and_heavy ll _ hvll h1.2
          refine ⟨by rw [h2.1, h1.1]; simp [ropeLen]; omega, h2.2, ?_⟩
          have hhr := rope_height_pos r; have hhlr := rope_height_pos lr
          have hA := mb_avl lr r halr har (by omega) (by omega)
          by_cases hb : ropeHeight lr = 1 ∧ ropeHeight r = 1
          · have hmb := mb_height_le_two lr r hb.1 hb.2; exact mb_avl ll _ hall hA (by omega) (by omega)
          · have hmb := mb_height_ge lr r hvlr hvr (by omega); exact mb_avl ll _ hall hA (by omega) (by omega)
        · simp only [hge, ↓reduceIte]
          cases lr with
          | leaf _ => have := rope_height_pos ll; simp [ropeHeight] at hge; omega
          | branch lrl lrr =>
              dsimp only
              rcases hvlr with ⟨_, hvlrl, hvlrr⟩; rcases halr with ⟨hlrl_lrr, hlrr_lrl, halrl, halrr⟩
              simp only [ropeHeight] at hL hd1 hd2 hge hll_lr hlr_ll
              have h1 := merge_or_branch_preserves_len_and_heavy ll lrl hvll hvlrl
              have h2 := merge_or_branch_preserves_len_and_heavy lrr r hvlrr hvr
              have h3 := merge_or_branch_preserves_len_and_heavy _ _ h1.2 h2.2
              refine ⟨by rw [h3.1, h1.1, h2.1]; simp [ropeLen]; omega, h3.2, ?_⟩
              have hA1 := mb_avl ll lrl hall halrl (by omega) (by omega)
              have hA2 := mb_avl lrr r halrr har (by omega) (by omega)
              have hr1 := rope_height_pos r; have hll1 := rope_height_pos ll
              have hlrl1 := rope_height_pos lrl; have hlrr1 := rope_height_pos lrr
              by_cases hrEq1 : ropeHeight r = 1
              · have hmb1 := mb_height_le_two ll lrl (by omega) (by omega)
                have hmb2 := mb_height_le_two lrr r (by omega) hrEq1
                exact mb_avl _ _ hA1 hA2 (by omega) (by omega)
              · have hmb1 := mb_height_ge ll lrl hvll hvlrl (Or.inl (by omega))
                have hmb2 := mb_height_ge lrr r hvlrr hvr (Or.inr (by omega))
                exact mb_avl _ _ hA1 hA2 (by omega) (by omega)
  · simp only [hL, ↓reduceIte]
    by_cases hR : ropeHeight r > ropeHeight l + 1
    · simp only [hR, ↓reduceIte]
      cases r with
      | leaf _ => have := rope_height_pos l; simp [ropeHeight] at hR
      | branch rl rr =>
          dsimp only
          rcases hvr with ⟨_, hvrl, hvrr⟩; rcases har with ⟨hrl_rr, hrr_rl, harl, harr⟩
          simp only [ropeHeight] at hR hd1 hd2
          by_cases hge : ropeHeight rr ≥ ropeHeight rl
          · simp only [hge, ↓reduceIte]
            have h1 := merge_or_branch_preserves_len_and_heavy l rl hvl hvrl
            have h2 := merge_or_branch_preserves_len_and_heavy _ rr h1.2 hvrr
            refine ⟨by rw [h2.1, h1.1]; simp [ropeLen]; omega, h2.2, ?_⟩
            have hhl := rope_height_pos l; have hhrl := rope_height_pos rl
            have hA := mb_avl l rl hal harl (by omega) (by omega)
            by_cases hb : ropeHeight l = 1 ∧ ropeHeight rl = 1
            · have hmb := mb_height_le_two l rl hb.1 hb.2; exact mb_avl _ rr hA harr (by omega) (by omega)
            · have hmb := mb_height_ge l rl hvl hvrl (by omega); exact mb_avl _ rr hA harr (by omega) (by omega)
          · simp only [hge, ↓reduceIte]
            cases rl with
            | leaf _ => have := rope_height_pos rr; simp [ropeHeight] at hge; omega
            | branch rll rlr =>
                dsimp only
                rcases hvrl with ⟨_, hvrll, hvrlr⟩; rcases harl with ⟨hrll_rlr, hrlr_rll, harll, harlr⟩
                simp only [ropeHeight] at hR hd1 hd2 hge hrl_rr hrr_rl
                have h1 := merge_or_branch_preserves_len_and_heavy l rll hvl hvrll
                have h2 := merge_or_branch_preserves_len_and_heavy rlr rr hvrlr hvrr
                have h3 := merge_or_branch_preserves_len_and_heavy _ _ h1.2 h2.2
                refine ⟨by rw [h3.1, h1.1, h2.1]; simp [ropeLen]; omega, h3.2, ?_⟩
                have hA1 := mb_avl l rll hal harll (by omega) (by omega)
                have hA2 := mb_avl rlr rr harlr harr (by omega) (by omega)
                have hl1 := rope_height_pos l; have hrr1 := rope_height_pos rr
                have hrll1 := rope_height_pos rll; have hrlr1 := rope_height_pos rlr
                by_cases hlEq1 : ropeHeight l = 1
                · have hmb1 := mb_height_le_two l rll hlEq1 (by omega)
                  have hmb2 := mb_height_le_two rlr rr (by omega) (by omega)
                  exact mb_avl _ _ hA1 hA2 (by omega) (by omega)
                · have hmb1 := mb_height_ge l rll hvl hvrll (Or.inl (by omega))
                  have hmb2 := mb_height_ge rlr rr hvrlr hvrr (Or.inr (by omega))
                  exact mb_avl _ _ hA1 hA2 (by omega) (by omega)
    · simp only [hR, ↓reduceIte]
      have h := merge_or_branch_preserves_len_and_heavy l r hvl hvr
      exact ⟨h.1, h.2, mb_avl l r hal har (by omega) (by omega)⟩

theorem merge_or_branch_eliminates_tiny_branch_counterexample :
    mergeOrBranch (.leaf 1) (.leaf 1) = .leaf 2 ∧
    ropeHeight (mergeOrBranch (.leaf 1) (.leaf 1)) = 1 ∧
    ropeLeaves (mergeOrBranch (.leaf 1) (.leaf 1)) = 1 := by
  decide

end FerroLean.Performance.Utf16RopeHeavyBranchProof
