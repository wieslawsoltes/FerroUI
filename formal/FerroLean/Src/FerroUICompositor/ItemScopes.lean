/-!
  # FerroLean.Src.FerroUICompositor.ItemScopes

  Which drawing items the clip of another item cuts
  (`src/FerroUI.Compositor/item_scopes.rs`; desktop-performance.md, section 9.115).

  The items of a composition visual are the visual tree below it, each visual before what is under it. An item that
  clips says how many items are under its visual, and nothing else is said. `place_scopes` goes over the items once and
  keeps the clips it is in.

  `the_walk_finds_the_nearest_clip_above`: what it gives each item is the nearest visual above it that clips, for every
  tree, wherever the tree starts in the list, and whatever comes after it.
-/

namespace FerroLean.Src.FerroUICompositor.ItemScopes

/-- Visuals next to one another: the first, whether it clips, what is under it, and the ones after it. -/
inductive Visuals where
  | none
  | visual (clips : Bool) (under : Visuals) (after : Visuals)

/-- How many items they are. -/
def Visuals.count : Visuals → Nat
  | none => 0
  | visual _ under after => 1 + under.count + after.count

/-- What each item says of itself: how many items after it its clip cuts, 0 for a visual that does not clip. -/
def Visuals.items : Visuals → List Nat
  | none => []
  | visual clips under after => (if clips then under.count else 0) :: (under.items ++ after.items)

/-- The nearest visual above each item that clips, by its place, for visuals from the place `at` on that are all in the
clip `scope`. -/
def Visuals.scopes (at_ : Nat) (scope : Option Nat) : Visuals → List (Option Nat)
  | none => []
  | visual clips under after =>
    scope :: (under.scopes (at_ + 1) (if clips then some at_ else scope) ++ after.scopes (at_ + 1 + under.count) scope)

/-- A clip the walk is in: the place of its item, and of the last item it cuts. -/
structure Open where
  item : Nat
  last : Nat

/-- The clips that do not end before the place `at_`, the innermost first. -/
def left (at_ : Nat) : List Open → List Open
  | [] => []
  | clip :: outer => if clip.last < at_ then left at_ outer else clip :: outer

/-- `place_scopes`. -/
def place (at_ : Nat) (clips : List Open) : List Nat → List (Option Nat)
  | [] => []
  | below :: rest =>
    let clips := left at_ clips
    (clips.head?.map Open.item) :: place (at_ + 1) (if below = 0 then clips else ⟨at_, at_ + below⟩ :: clips) rest

private theorem left_ends (at_ : Nat) (clips : List Open) : ∀ clip ∈ (left at_ clips).head?, at_ ≤ clip.last := by
  induction clips with
  | nil => simp [left]
  | cons clip outer ih =>
    by_cases h : clip.last < at_
    · simpa [left, h] using ih
    · simp only [left, h, ite_false, List.head?_cons, Option.mem_def, Option.some.injEq]
      rintro _ rfl
      omega

private theorem left_later {at_ later : Nat} (h : at_ ≤ later) (clips : List Open) :
    left later (left at_ clips) = left later clips := by
  induction clips with
  | nil => rfl
  | cons clip outer ih =>
    by_cases ended : clip.last < at_
    · have : clip.last < later := by omega
      simp [left, ended, this, ih]
    · simp [left, ended]

/-- A walk only asks the clips that are left where it goes on. -/
private theorem place_left (at_ : Nat) (first second : List Open) (rest : List Nat)
    (h : left at_ first = left at_ second) : place at_ first rest = place at_ second rest := by
  cases rest with
  | nil => rfl
  | cons below rest => simp only [place, h]

/-- Clips that reach a later place are the ones left there. -/
private theorem left_same {at_ later : Nat} (h : at_ ≤ later) (clips : List Open)
    (reach : ∀ clip ∈ (left at_ clips).head?, later ≤ clip.last) : left later clips = left at_ clips := by
  rw [← left_later h]
  cases kept : left at_ clips with
  | nil => rfl
  | cons clip outer =>
    have : later ≤ clip.last := reach clip (by simp [kept])
    have : ¬ clip.last < later := by omega
    simp [left, this]

private theorem place_visuals (visuals : Visuals) : ∀ (at_ : Nat) (clips : List Open) (rest : List Nat),
    (∀ clip ∈ (left at_ clips).head?, at_ + visuals.count ≤ clip.last + 1) →
    place at_ clips (visuals.items ++ rest)
      = visuals.scopes at_ ((left at_ clips).head?.map Open.item) ++ place (at_ + visuals.count) clips rest := by
  induction visuals with
  | none => intro at_ clips rest _; simp [Visuals.items, Visuals.scopes, Visuals.count]
  | visual cuts under after under_ih after_ih =>
    intro at_ clips rest reach
    simp only [Visuals.count] at reach
    -- What is after the visual and what is under it.
    have after_place : place (at_ + 1 + under.count) clips (after.items ++ rest)
        = after.scopes (at_ + 1 + under.count) ((left at_ clips).head?.map Open.item)
          ++ place (at_ + 1 + under.count + after.count) clips rest := by
      have after_ih := after_ih (at_ + 1 + under.count) clips rest
      by_cases empty : after.count = 0
      · rw [after_ih (fun clip h => by have := left_ends _ _ clip h; omega)]
        cases after with
        | none => rfl
        | visual _ _ _ => simp [Visuals.count] at empty
      · have same : left (at_ + 1 + under.count) clips = left at_ clips :=
          left_same (by omega) clips (fun clip h => by have := reach clip h; omega)
        rw [same] at after_ih
        exact after_ih (fun clip h => by have := reach clip h; omega)
    have under_place : ∀ inner : List Open,
        left (at_ + 1 + under.count) inner = left (at_ + 1 + under.count) clips →
        (∀ clip ∈ (left (at_ + 1) inner).head?, at_ + 1 + under.count ≤ clip.last + 1) →
        place (at_ + 1) inner (under.items ++ (after.items ++ rest))
          = under.scopes (at_ + 1) ((left (at_ + 1) inner).head?.map Open.item)
            ++ place (at_ + 1 + under.count) clips (after.items ++ rest) := by
      intro inner same inner_reach
      rw [under_ih (at_ + 1) inner (after.items ++ rest) inner_reach, place_left _ inner clips _ same]
    have total : at_ + (1 + under.count + after.count) = at_ + 1 + under.count + after.count := by omega
    simp only [Visuals.items, Visuals.scopes, Visuals.count, List.cons_append, List.append_assoc, place, total]
    congr 1
    rw [← after_place]
    by_cases empty : under.count = 0
    · -- Nothing is under it: whether it clips makes no difference.
      have none_under : under = Visuals.none := by
        cases under with
        | none => rfl
        | visual _ _ _ => simp [Visuals.count] at empty
      subst none_under
      simp only [Visuals.items, Visuals.scopes, Visuals.count, List.nil_append, Nat.add_zero, ite_self, ite_true]
      exact place_left (at_ + 1) (left at_ clips) clips _ (left_later (Nat.le_succ at_) clips)
    · cases cuts with
      | true =>
        simp only [ite_true, empty, ite_false]
        rw [under_place]
        · have : ¬ at_ + under.count < at_ + 1 := by omega
          simp [left, this]
        · have : at_ + under.count < at_ + 1 + under.count := by omega
          simp only [left, this, ite_true]
          exact left_later (by omega) clips
        · have : ¬ at_ + under.count < at_ + 1 := by omega
          simp only [left, this, ite_false, List.head?_cons, Option.mem_def, Option.some.injEq]
          rintro _ rfl
          simp only []
          omega
      | false =>
        have same : left (at_ + 1) (left at_ clips) = left at_ clips := by
          rw [left_later (by omega)]
          exact left_same (by omega) clips (fun clip h => by have := reach clip h; omega)
        simp only [Bool.false_eq_true, ite_false, ite_true]
        rw [under_place _ (left_later (by omega) clips), same]
        rw [same]
        intro clip h
        have := reach clip h
        omega

/-- What the walk gives each item is the nearest visual above it that clips. The items may start anywhere in the list,
in clips that cut them all, and others may follow. -/
theorem the_walk_finds_the_nearest_clip_above (visuals : Visuals) (at_ : Nat) (clips : List Open) (rest : List Nat)
    (around : ∀ clip ∈ (left at_ clips).head?, at_ + visuals.count ≤ clip.last + 1) :
    place at_ clips (visuals.items ++ rest)
      = visuals.scopes at_ ((left at_ clips).head?.map Open.item) ++ place (at_ + visuals.count) clips rest :=
  place_visuals visuals at_ clips rest around

/-- The whole list of a composition visual. -/
theorem the_scopes_of_a_list_are_those_of_its_tree (visuals : Visuals) :
    place 0 [] visuals.items = visuals.scopes 0 none := by
  have := the_walk_finds_the_nearest_clip_above visuals 0 [] [] (by simp [left])
  simpa [place, left] using this

end FerroLean.Src.FerroUICompositor.ItemScopes
