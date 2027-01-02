/-!
  # FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01

  Machine-checked 2D layout geometry and non-overlapping constraint specifications
  for FerroUI opt-in verified layouts (`src/FerroUI.Verified/layout.rs`):
  1. Sound and complete 2D non-overlapping (`pairwiseDisjoint`) checker over `LayoutRect`.
  2. `StackPanel` arrange: proves pairwise non-overlapping placement for arbitrary
     child sizes, orientation, and spacing, plus container containment.
  3. `DockPanel` arrange: proves iterative carving (`Left`/`Top`/`Right`/`Bottom`
     plus optional `LastChildFill`) yields strictly contained, pairwise non-overlapping rects.
-/

namespace FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01

/-- Axis-aligned non-negative integer layout rectangle `(x, y, width, height)`. -/
structure LayoutRect where
  x : Nat
  y : Nat
  width : Nat
  height : Nat
  deriving Repr, DecidableEq

/-- Two rectangles are non-overlapping (interior-disjoint) iff separated along X or Y. -/
def rectDisjoint (a b : LayoutRect) : Prop :=
  a.x + a.width ≤ b.x ∨ b.x + b.width ≤ a.x ∨
  a.y + a.height ≤ b.y ∨ b.y + b.height ≤ a.y

/-- Executable boolean non-overlapping predicate matching Rust `LayoutRect::is_disjoint`. -/
def rectDisjointBool (a b : LayoutRect) : Bool :=
  decide (a.x + a.width ≤ b.x) || decide (b.x + b.width ≤ a.x) ||
  decide (a.y + a.height ≤ b.y) || decide (b.y + b.height ≤ a.y)

/-- Containment predicate: `inner` lies completely within `outer`. -/
def rectContainedIn (inner outer : LayoutRect) : Prop :=
  outer.x ≤ inner.x ∧ outer.y ≤ inner.y ∧
  inner.x + inner.width ≤ outer.x + outer.width ∧
  inner.y + inner.height ≤ outer.y + outer.height

/-- Executable containment predicate matching Rust `LayoutRect::is_contained_in`. -/
def rectContainedBool (inner outer : LayoutRect) : Bool :=
  decide (outer.x ≤ inner.x) && decide (outer.y ≤ inner.y) &&
  decide (inner.x + inner.width ≤ outer.x + outer.width) &&
  decide (inner.y + inner.height ≤ outer.y + outer.height)

/-- Pairwise non-overlapping invariant over a list of arranged child rectangles. -/
def pairwiseDisjoint : List LayoutRect → Prop
  | [] => True
  | r :: rs => (∀ q ∈ rs, rectDisjoint r q) ∧ pairwiseDisjoint rs

/-- Executable O(n²) non-overlapping constraint verifier (`check_non_overlapping`). -/
def checkNonOverlapping : List LayoutRect → Bool
  | [] => true
  | r :: rs => rs.all (rectDisjointBool r) && checkNonOverlapping rs

theorem rect_disjoint_bool_iff (a b : LayoutRect) :
    rectDisjointBool a b = true ↔ rectDisjoint a b := by
  unfold rectDisjointBool rectDisjoint
  simp only [Bool.or_eq_true, decide_eq_true_eq, or_assoc]

theorem rect_disjoint_symm (a b : LayoutRect) (h : rectDisjoint a b) : rectDisjoint b a := by
  unfold rectDisjoint at *
  omega

theorem rect_contained_bool_iff (inner outer : LayoutRect) :
    rectContainedBool inner outer = true ↔ rectContainedIn inner outer := by
  unfold rectContainedBool rectContainedIn
  simp only [Bool.and_eq_true, decide_eq_true_eq, and_assoc]

theorem rect_disjoint_of_contained_right (a b outer : LayoutRect)
    (hdis : rectDisjoint a outer) (hsub : rectContainedIn b outer) :
    rectDisjoint a b := by
  unfold rectDisjoint rectContainedIn at *
  omega

/-- Soundness and completeness of `checkNonOverlapping` wrt `pairwiseDisjoint`. -/
theorem check_non_overlapping_sound_complete (rects : List LayoutRect) :
    checkNonOverlapping rects = true ↔ pairwiseDisjoint rects := by
  induction rects with
  | nil => simp [checkNonOverlapping, pairwiseDisjoint]
  | cons r rs ih =>
    simp only [checkNonOverlapping, pairwiseDisjoint, Bool.and_eq_true, List.all_eq_true]
    constructor
    · rintro ⟨hall, hrest⟩
      exact ⟨fun q hq => (rect_disjoint_bool_iff r q).mp (hall q hq), ih.mp hrest⟩
    · rintro ⟨hall, hrest⟩
      exact ⟨fun q hq => (rect_disjoint_bool_iff r q).mpr (hall q hq), ih.mpr hrest⟩

/-- `StackPanel` verified arrange kernel placing children sequentially along X or Y. -/
def stackArrangeAux (horizontal : Bool) (spacing cross cursor : Nat) : List Nat → List LayoutRect
  | [] => []
  | sz :: rest =>
    let rect :=
      if horizontal then ⟨cursor, 0, sz, cross⟩
      else ⟨0, cursor, cross, sz⟩
    rect :: stackArrangeAux horizontal spacing cross (cursor + sz + spacing) rest

def stackArrangeRects (horizontal : Bool) (spacing cross : Nat) (sizes : List Nat) : List LayoutRect :=
  stackArrangeAux horizontal spacing cross 0 sizes

private theorem stack_arrange_aux_cursor_ge (horizontal : Bool) (spacing cross cursor : Nat)
    (sizes : List Nat) :
    ∀ r ∈ stackArrangeAux horizontal spacing cross cursor sizes,
      (if horizontal then cursor ≤ r.x else cursor ≤ r.y) := by
  induction sizes generalizing cursor with
  | nil => intro r hr; cases hr
  | cons sz rest ih =>
    intro r hr
    simp only [stackArrangeAux, List.mem_cons] at hr
    rcases hr with rfl | hmem
    · cases horizontal <;> simp
    · have hrec := ih (cursor + sz + spacing) r hmem
      cases horizontal <;> simp at hrec ⊢ <;> omega

private theorem stack_arrange_aux_disjoint (horizontal : Bool) (spacing cross cursor : Nat)
    (sizes : List Nat) :
    pairwiseDisjoint (stackArrangeAux horizontal spacing cross cursor sizes) := by
  induction sizes generalizing cursor with
  | nil => trivial
  | cons sz rest ih =>
    simp only [stackArrangeAux, pairwiseDisjoint]
    refine ⟨?_, ih (cursor + sz + spacing)⟩
    intro q hq
    have hge := stack_arrange_aux_cursor_ge horizontal spacing cross (cursor + sz + spacing) rest q hq
    cases horizontal <;> simp [rectDisjoint] at hge ⊢ <;> omega

/-- Every `StackPanel` arrangement is pairwise non-overlapping for arbitrary sizes and spacing. -/
theorem stack_arrange_pairwise_non_overlapping (horizontal : Bool) (spacing cross : Nat)
    (sizes : List Nat) :
    pairwiseDisjoint (stackArrangeRects horizontal spacing cross sizes) ∧
    checkNonOverlapping (stackArrangeRects horizontal spacing cross sizes) = true := by
  have h := stack_arrange_aux_disjoint horizontal spacing cross 0 sizes
  exact ⟨h, (check_non_overlapping_sound_complete _).mpr h⟩

/-- Total main-axis extent consumed by `stackArrangeAux` starting from `cursor`. -/
def stackEndCursor (spacing cursor : Nat) : List Nat → Nat
  | [] => cursor
  | sz :: rest => stackEndCursor spacing (cursor + sz + spacing) rest

private theorem stack_arrange_aux_bounded (horizontal : Bool) (spacing cross cursor boundMain boundCross : Nat)
    (sizes : List Nat)
    (hcross : cross ≤ boundCross)
    (hmain : stackEndCursor spacing cursor sizes ≤ boundMain) :
    ∀ r ∈ stackArrangeAux horizontal spacing cross cursor sizes,
      rectContainedIn r (if horizontal then ⟨0, 0, boundMain, boundCross⟩ else ⟨0, 0, boundCross, boundMain⟩) := by
  have hmono : ∀ c xs, c ≤ stackEndCursor spacing c xs := by
    intro c xs
    induction xs generalizing c with
    | nil => exact Nat.le_refl c
    | cons s ss ihs =>
      simp only [stackEndCursor]
      have h1 := ihs (c + s + spacing)
      omega
  induction sizes generalizing cursor with
  | nil => intro r hr; cases hr
  | cons sz rest ih =>
    intro r hr
    simp only [stackArrangeAux, List.mem_cons] at hr
    simp only [stackEndCursor] at hmain
    rcases hr with rfl | hmem
    · have hcur := hmono (cursor + sz + spacing) rest
      cases horizontal <;> simp [rectContainedIn] <;> omega
    · exact ih (cursor + sz + spacing) hmain r hmem

/-- When total stack extent fits within the container, every arranged child is strictly contained. -/
theorem stack_arrange_contained_in_bounds (horizontal : Bool) (spacing cross availMain availCross : Nat)
    (sizes : List Nat)
    (hcross : cross ≤ availCross)
    (hmain : stackEndCursor spacing 0 sizes ≤ availMain) :
    ∀ r ∈ stackArrangeRects horizontal spacing cross sizes,
      rectContainedIn r (if horizontal then ⟨0, 0, availMain, availCross⟩ else ⟨0, 0, availCross, availMain⟩) :=
  stack_arrange_aux_bounded horizontal spacing cross 0 availMain availCross sizes hcross hmain

/-- Dock sides matching `ferroui_controls::Dock`. -/
inductive DockSide where
  | left | top | right | bottom
  deriving Repr, DecidableEq

/-- Carves one docked child strip from `rem`, returning `(placedRect, newRemainingRect)`. -/
def dockCarveOne (rem : LayoutRect) (side : DockSide) (w h : Nat) : LayoutRect × LayoutRect :=
  match side with
  | .left =>
    let cw := min rem.width w
    (⟨rem.x, rem.y, cw, rem.height⟩, ⟨rem.x + cw, rem.y, rem.width - cw, rem.height⟩)
  | .right =>
    let cw := min rem.width w
    (⟨rem.x + (rem.width - cw), rem.y, cw, rem.height⟩, ⟨rem.x, rem.y, rem.width - cw, rem.height⟩)
  | .top =>
    let ch := min rem.height h
    (⟨rem.x, rem.y, rem.width, ch⟩, ⟨rem.x, rem.y + ch, rem.width, rem.height - ch⟩)
  | .bottom =>
    let ch := min rem.height h
    (⟨rem.x, rem.y + (rem.height - ch), rem.width, ch⟩, ⟨rem.x, rem.y, rem.width, rem.height - ch⟩)

/-- Verified `DockPanel` arrange producing rects for all children (optional `lastChildFill`). -/
def dockArrangeAux (rem : LayoutRect) (lastChildFill : Bool) : List (DockSide × Nat × Nat) → List LayoutRect
  | [] => []
  | [(side, w, h)] =>
    if lastChildFill then [rem]
    else [(dockCarveOne rem side w h).1]
  | (side, w, h) :: rest =>
    let (placed, rem') := dockCarveOne rem side w h
    placed :: dockArrangeAux rem' lastChildFill rest

def dockArrangeRects (container : LayoutRect) (lastChildFill : Bool)
    (children : List (DockSide × Nat × Nat)) : List LayoutRect :=
  dockArrangeAux container lastChildFill children

private theorem dock_carve_invariants (rem : LayoutRect) (side : DockSide) (w h : Nat) :
    let (p, r') := dockCarveOne rem side w h
    rectContainedIn p rem ∧ rectContainedIn r' rem ∧ rectDisjoint p r' := by
  cases side <;> simp [dockCarveOne, rectContainedIn, rectDisjoint] <;> omega

private theorem rect_contained_trans (a b c : LayoutRect)
    (h1 : rectContainedIn a b) (h2 : rectContainedIn b c) :
    rectContainedIn a c := by
  unfold rectContainedIn at *
  omega

private theorem dock_arrange_aux_invariants (rem : LayoutRect) (fill : Bool)
    (children : List (DockSide × Nat × Nat)) :
    (∀ r ∈ dockArrangeAux rem fill children, rectContainedIn r rem) ∧
    pairwiseDisjoint (dockArrangeAux rem fill children) := by
  induction children generalizing rem with
  | nil => exact ⟨(fun _ h => by cases h), trivial⟩
  | cons c cs ih =>
    rcases c with ⟨side, w, h⟩
    cases cs with
    | nil =>
      cases fill with
      | true =>
        simp only [dockArrangeAux, ↓reduceIte, List.mem_singleton, pairwiseDisjoint]
        exact ⟨(fun r hr => by subst hr; unfold rectContainedIn; omega), ⟨(fun _ hm => by cases hm), trivial⟩⟩
      | false =>
        have hc := dock_carve_invariants rem side w h
        simp only [dockArrangeAux, Bool.false_eq_true, ↓reduceIte, List.mem_singleton, pairwiseDisjoint]
        exact ⟨(fun r hr => by subst hr; exact hc.1), ⟨(fun _ hm => by cases hm), trivial⟩⟩
    | cons c2 cs2 =>
      simp only [dockArrangeAux]
      have hc := dock_carve_invariants rem side w h
      have hrec := ih (dockCarveOne rem side w h).2
      refine ⟨?_, ?_⟩
      · intro r hr
        simp only [List.mem_cons] at hr
        rcases hr with rfl | hmem
        · exact hc.1
        · exact rect_contained_trans r (dockCarveOne rem side w h).2 rem (hrec.1 r hmem) hc.2.1
      · simp only [pairwiseDisjoint]
        refine ⟨?_, hrec.2⟩
        intro q hq
        exact rect_disjoint_of_contained_right _ q _ hc.2.2 (hrec.1 q hq)

/-- Every `DockPanel` arrangement is strictly contained in the container AND pairwise non-overlapping. -/
theorem dock_arrange_non_overlapping_and_contained (container : LayoutRect) (fill : Bool)
    (children : List (DockSide × Nat × Nat)) :
    (∀ r ∈ dockArrangeRects container fill children, rectContainedIn r container) ∧
    pairwiseDisjoint (dockArrangeRects container fill children) ∧
    checkNonOverlapping (dockArrangeRects container fill children) = true := by
  have h := dock_arrange_aux_invariants container fill children
  exact ⟨h.1, h.2, (check_non_overlapping_sound_complete _).mpr h.2⟩

end FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01
