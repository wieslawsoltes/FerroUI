/-!
  # FerroLean.Src.FerroUIBase.FollowedVisuals

  An adorner follows a visual that may have no composition visual of its own (`src/FerroUI.Base/rendering/composition/adorners.rs`). Its place is looked at
  at the end of a frame, and only of one in which something moved it: a visual that is followed, or one that moves what is below it.
-/

namespace FerroLean.Src.FerroUIBase.FollowedVisuals

structure Adorners where
  /-- Each adorner with the visual it follows. -/
  followed : List (Nat × Nat) := []
  /-- The visuals that are followed, and some that were. -/
  adorned : List Nat := []
  isMoved : Bool := false

inductive Step where
  | follow (adorner adorned : Nat) (isPlaced : Bool)
  | leave (adorner : Nat)
  /-- An update pass looks at a visual; whether it moves the places below it. -/
  | look (visual : Nat) (movesBelow : Bool)
  /-- The end of a frame: what moved is placed. -/
  | place

def step (a : Adorners) : Step → Adorners
  | .follow adorner adorned isPlaced =>
    { followed := (adorner, adorned) :: a.followed.filter (fun one => one.1 != adorner), adorned := adorned :: a.adorned, isMoved := a.isMoved || !isPlaced }
  | .leave adorner => { a with followed := a.followed.filter (fun one => one.1 != adorner) }
  | .look visual movesBelow => if !a.isMoved && !a.followed.isEmpty then { a with isMoved := movesBelow || a.adorned.contains visual } else a
  | .place => if a.isMoved then { a with isMoved := false, adorned := a.followed.map (·.2) } else a

/-- Every visual that is followed is among those a pass is asked about. -/
def KnowsAll (a : Adorners) : Prop := ∀ one ∈ a.followed, one.2 ∈ a.adorned

theorem each_step_knows_all (a : Adorners) (s : Step) (knows : KnowsAll a) : KnowsAll (step a s) := by
  cases s with
  | follow adorner adorned isPlaced =>
    intro one isThere
    rcases List.mem_cons.mp isThere with rfl | rest
    · exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ (knows one (List.mem_filter.mp rest).1)
  | leave adorner => exact fun one isThere => knows one (List.mem_filter.mp isThere).1
  | look visual movesBelow =>
    simp only [step]
    split
    · exact fun one isThere => knows one isThere
    · exact knows
  | place =>
    simp only [step]
    split
    · exact fun one isThere => List.mem_map_of_mem isThere
    · exact knows

theorem all_that_is_followed_is_known (steps : List Step) : KnowsAll (steps.foldl step {}) := by
  suffices h : ∀ a, KnowsAll a → KnowsAll (steps.foldl step a) from h {} (fun one isThere => absurd isThere List.not_mem_nil)
  induction steps with
  | nil => exact fun _ knows => knows
  | cons s rest later => exact fun a knows => later _ (each_step_knows_all a s knows)

/-- After any frames, a pass that looks at a visual somebody follows, or at one that moves what is below it, has the adorners placed at the end. -/
theorem what_is_followed_is_placed_again (steps : List Step) (adorner visual looked : Nat) (movesBelow : Bool)
    (isFollowed : (adorner, visual) ∈ (steps.foldl step {}).followed) (isAsked : looked = visual ∨ movesBelow = true) :
    (step (steps.foldl step {}) (.look looked movesBelow)).isMoved = true := by
  have known := all_that_is_followed_is_known steps _ isFollowed
  generalize steps.foldl step {} = a at isFollowed known
  have some : a.followed.isEmpty = false := by
    cases h : a.followed with
    | nil => rw [h] at isFollowed; exact absurd isFollowed List.not_mem_nil
    | cons _ _ => rfl
  simp only [step]
  cases moved : a.isMoved with
  | true => simp [moved]
  | false =>
    rcases isAsked with rfl | yes
    · simp [some, known]
    · simp [some, yes]

/-- Without an adorner nothing is ever placed: a pass asks for nothing. -/
theorem without_adorners_nothing_moves (a : Adorners) (none : a.followed = []) (visual : Nat) (movesBelow : Bool) : step a (.look visual movesBelow) = a := by
  simp [step, none]

end FerroLean.Src.FerroUIBase.FollowedVisuals
