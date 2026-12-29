/-!
  # FerroLean.Src.FerroUIBase.StylePlacePasses

  A panel tells the children whose place turned, one after the other, and a handler of one may change the children again.
  The panel looks at each child as it is when its turn comes, not as it was when the change began. Then no child is left
  with an old state, however deep changes go into each other, and a child that is right by then is told nothing.
-/

namespace FerroLean.Src.FerroUIBase.StylePlacePasses

variable {State : Type} [DecidableEq State]

structure Panel (State : Type) where
  /-- The state each child should have, by its place now. -/
  now : Nat → State
  /-- The state it was given last. -/
  given : Nat → State
  /-- False when changes went deeper than was looked at. -/
  ended : Bool := true

variable (children : List Nat)

/-- The children whose state is another one in `now`: what the panel counts out. -/
def turned (now next : Nat → State) : List Nat := children.filter (fun c => now c ≠ next c)

/-- A pass over children that turned. `handler` has the states all children should have after the change that a child makes
    when it is given its state; that change has a pass of its own, and then this one goes on. -/
def pass (handler : Nat → Nat → State → Option (Nat → State)) : Nat → List Nat → Panel State → Panel State
  | _, [], p => p
  | fuel, c :: rest, p =>
    if p.given c = p.now c then pass handler fuel rest p else
      let after : Panel State := { p with given := fun x => if x = c then p.now c else p.given x }
      match handler fuel c (p.now c) with
      | none => pass handler fuel rest after
      | some next => match fuel with
        | 0 => { after with ended := false }
        | fuel + 1 => pass handler (fuel + 1) rest (pass handler fuel (turned children p.now next) { after with now := next })
termination_by fuel l => (fuel, l.length)

theorem what_did_not_end_stays (handler : Nat → Nat → State → Option (Nat → State)) (fuel : Nat) (l : List Nat) (p : Panel State) (h : p.ended = false) :
    (pass children handler fuel l p).ended = false := by
  induction fuel generalizing l p with
  | zero =>
    induction l generalizing p with
    | nil => unfold pass; exact h
    | cons c rest ih =>
      unfold pass; split
      · exact ih p h
      · dsimp only; split
        · exact ih _ h
        · rfl
  | succ n deeper =>
    induction l generalizing p with
    | nil => unfold pass; exact h
    | cons c rest ih =>
      unfold pass; split
      · exact ih p h
      · dsimp only; split
        · exact ih _ h
        · exact ih _ (deeper _ _ h)

/-- Whoever has an old state is on the list of some pass that is still under way: after the last one nobody has. `others`:
    the children that outer passes have still before them. -/
theorem who_is_not_right_is_before_an_outer_pass (handler : Nat → Nat → State → Option (Nat → State)) (fuel : Nat) (l others : List Nat) (p : Panel State)
    (listed : ∀ c, c ∈ children → p.given c ≠ p.now c → c ∈ l ∨ c ∈ others) (ended : (pass children handler fuel l p).ended = true) :
    ∀ c, c ∈ children → (pass children handler fuel l p).given c ≠ (pass children handler fuel l p).now c → c ∈ others := by
  induction fuel generalizing l others p with
  | zero =>
    induction l generalizing p with
    | nil => unfold pass; intro c hc x; simpa using listed c hc x
    | cons a rest ih =>
      unfold pass at ended ⊢
      by_cases same : p.given a = p.now a
      · simp only [same, ite_true] at ended ⊢
        refine ih p (fun c hc x => ?_) ended
        rcases listed c hc x with h | h
        · rcases List.mem_cons.mp h with rfl | h
          · exact absurd same x
          · exact .inl h
        · exact .inr h
      · simp only [same, ite_false] at ended ⊢
        cases hh : handler 0 a (p.now a) with
        | some next => simp [hh] at ended
        | none =>
          simp only [hh] at ended ⊢
          refine ih _ (fun c hc x => ?_) ended
          by_cases ca : c = a
          · subst ca; simp at x
          · simp only [ca, ite_false] at x
            rcases listed c hc x with h | h
            · exact .inl ((List.mem_cons.mp h).resolve_left ca)
            · exact .inr h
  | succ n deeper =>
    induction l generalizing p with
    | nil => unfold pass; intro c hc x; simpa using listed c hc x
    | cons a rest ih =>
      unfold pass at ended ⊢
      by_cases same : p.given a = p.now a
      · simp only [same, ite_true] at ended ⊢
        refine ih p (fun c hc x => ?_) ended
        rcases listed c hc x with h | h
        · rcases List.mem_cons.mp h with rfl | h
          · exact absurd same x
          · exact .inl h
        · exact .inr h
      · simp only [same, ite_false] at ended ⊢
        have after : ∀ c, c ∈ children → (if c = a then p.now a else p.given c) ≠ p.now c → c ∈ rest ∨ c ∈ others := by
          intro c hc x
          by_cases ca : c = a
          · subst ca; simp at x
          · simp only [ca, ite_false] at x
            rcases listed c hc x with h | h
            · exact .inl ((List.mem_cons.mp h).resolve_left ca)
            · exact .inr h
        cases hh : handler (n + 1) a (p.now a) with
        | none => simp only [hh] at ended ⊢; exact ih _ after ended
        | some next =>
          simp only [hh] at ended ⊢
          have inner : (pass children handler n (turned children p.now next) { now := next, given := fun x => if x = a then p.now a else p.given x, ended := p.ended }).ended = true := by
            cases e : (pass children handler n (turned children p.now next) { now := next, given := fun x => if x = a then p.now a else p.given x, ended := p.ended }).ended with
            | true => rfl
            | false => rw [what_did_not_end_stays children handler (n + 1) rest _ e] at ended; cases ended
          refine ih _ (fun c hc x => ?_) ended
          have := deeper (turned children p.now next) (rest ++ others) _ (fun c hc x => ?_) inner c hc x
          · simpa using this
          · by_cases moved : p.now c = next c
            · have := after c hc (by rw [moved]; exact x)
              exact .inr (by simpa using this)
            · exact .inl (by simp [turned, hc, moved])

/-- When the pass for a change is over, every child has the state of its place now. -/
theorem every_child_has_its_state (handler : Nat → Nat → State → Option (Nat → State)) (fuel : Nat) (before next : Nat → State)
    (ended : (pass children handler fuel (turned children before next) { now := next, given := before }).ended = true) (c : Nat) (here : c ∈ children) :
    (pass children handler fuel (turned children before next) { now := next, given := before }).given c =
      (pass children handler fuel (turned children before next) { now := next, given := before }).now c := by
  have h := who_is_not_right_is_before_an_outer_pass children handler fuel (turned children before next) [] { now := next, given := before }
    (fun c hc x => .inl (by simpa [turned, hc] using x)) ended c here
  exact Classical.byContradiction (fun x => by simpa using h x)

end FerroLean.Src.FerroUIBase.StylePlacePasses
