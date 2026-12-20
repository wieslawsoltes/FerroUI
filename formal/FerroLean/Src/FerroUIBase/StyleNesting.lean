/-!
  # FerroLean.Src.FerroUIBase.StyleNesting

  A step between two shared states that a handler interrupts (I12 of the design). The step works from what was told, and
  not from the state the element comes from: when a handler gives the element another state, the new step tells what
  differs from what was told so far, and the step it interrupted ends.
-/

namespace FerroLean.Src.FerroUIBase.StyleNesting

variable {State : Type} (value : State → Nat → Int) (properties : List Nat)

/-- The element while it is on its way: what was told of each property, the state it goes to, and whether a step was
    given up because there were more handlers than `fuel`. -/
structure Way (State : Type) where
  told : Nat → Int
  to : State
  ended : Bool := true

def tell (w : Way State) (p : Nat) : Way State := { w with told := fun q => if q = p then value w.to p else w.told q }

/-- Tells the properties one after the other. `handler` has the state that a handler of the change gives the element; it
    may be another one each time, so it knows how many were there before. -/
def go (handler : Nat → Nat → Int → Option State) : Nat → List Nat → Way State → Way State
  | _, [], w => w
  | fuel, p :: rest, w =>
    if w.told p = value w.to p then go handler fuel rest w else
      let after := tell value w p
      match handler fuel p (value w.to p) with
      | none => go handler fuel rest after
      | some to => match fuel with
        | 0 => { after with to, ended := false }
        | fuel + 1 => go handler fuel properties { after with to }
termination_by fuel ps => (fuel, ps.length)

/-- However handlers change the state, and however deep: when it is over every property was told the value of the state
    the element is in. Nothing is left from a state in between. -/
theorem what_was_told_is_the_state (handler : Nat → Nat → Int → Option State) (fuel : Nat) (rest : List Nat) (w : Way State)
    (before : ∀ p, p ∈ properties → p ∉ rest → w.told p = value w.to p) (ended : (go value properties handler fuel rest w).ended = true) :
    ∀ p, p ∈ properties → (go value properties handler fuel rest w).told p = value (go value properties handler fuel rest w).to p := by
  induction fuel generalizing rest w with
  | zero =>
    induction rest generalizing w with
    | nil => intro p hp; unfold go; exact before p hp (by simp)
    | cons q rest ih =>
      unfold go at ended ⊢
      by_cases same : w.told q = value w.to q
      · simp only [same, ite_true] at ended ⊢
        refine ih w (fun p hp out => ?_) ended
        by_cases c : p = q
        · subst c; exact same
        · exact before p hp (by simp [c, out])
      · simp only [same, ite_false] at ended ⊢
        cases h : handler 0 q (value w.to q) with
        | some to => simp [h] at ended
        | none =>
          simp only [h] at ended ⊢
          refine ih (tell value w q) (fun p hp out => ?_) ended
          by_cases c : p = q
          · subst c; simp [tell]
          · simpa [tell, c] using before p hp (by simp [c, out])
  | succ n deeper =>
    induction rest generalizing w with
    | nil => intro p hp; unfold go; exact before p hp (by simp)
    | cons q rest ih =>
      unfold go at ended ⊢
      by_cases same : w.told q = value w.to q
      · simp only [same, ite_true] at ended ⊢
        refine ih w (fun p hp out => ?_) ended
        by_cases c : p = q
        · subst c; exact same
        · exact before p hp (by simp [c, out])
      · simp only [same, ite_false] at ended ⊢
        cases h : handler (n + 1) q (value w.to q) with
        | some to => simp only [h] at ended ⊢; exact deeper properties _ (fun p hp out => absurd hp out) ended
        | none =>
          simp only [h] at ended ⊢
          refine ih (tell value w q) (fun p hp out => ?_) ended
          by_cases c : p = q
          · subst c; simp [tell]
          · simpa [tell, c] using before p hp (by simp [c, out])

/-- A step that goes on after its handler gave the element another state leaves a value of the state in between. -/
def goOn (handler : Nat → Int → Option State) (inner : List Nat) : List Nat → Way State → Way State
  | [], w => w
  | p :: rest, w =>
    let to := w.to
    let after := tell value w p
    match handler p (value to p) with
    | none => goOn handler inner rest after
    | some next => goOn handler inner rest { (inner.foldl (tell value) { after with to := next }) with to }

theorem a_step_that_goes_on_leaves_a_value_behind :
    let value := fun (s : Bool) (p : Nat) => if s then (5 + p : Int) else 100
    let w := goOn value (fun p v => if p = 0 ∧ v = 5 then some false else none) [0, 1] [0, 1] ⟨fun _ => 100, true, true⟩
    (w.told 0, w.told 1) = (100, 6) := by decide

end FerroLean.Src.FerroUIBase.StyleNesting
