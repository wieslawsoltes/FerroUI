/-!
  # FerroLean.Src.FerroUIBase.StyleAsking

  A setter that is a binding begins when it is asked for its value, and a source tells those that listen in the order in which they began. A look at all
  values asks the setters from the strongest down, each one whose property has no value from a stronger one yet. An element that goes from one shared
  state to another has a list of changes instead (`ValueStore::go` in `property_store/style_part.rs`), each at the place of the strongest setter of its
  property. A change whose setter has no value waits for the place of the next setter (`later_place`). Then the setters are asked in the order of a look,
  whichever of them have a value.
-/

namespace FerroLean.Src.FerroUIBase.StyleAsking

/-- A setter: its property, and whether it has a value. -/
abbrev Setter := Nat × Bool

/-- The places a look asks from `i` on, where the properties of `given` have a value already. -/
def look : List Setter → Nat → List Nat → List Nat
  | [], _, _ => []
  | (p, has) :: rest, i, given => if p ∈ given then look rest (i + 1) given else i :: look rest (i + 1) (if has then p :: given else given)

/-- The place of each property of nobody in `given`, that of its strongest setter: the list of changes. -/
def places : List Setter → Nat → List Nat → List (Nat × Nat)
  | [], _, _ => []
  | (p, _) :: rest, i, given => if p ∈ given then places rest (i + 1) given else (i, p) :: places rest (i + 1) (p :: given)

/-- A change waits among the others by its place. -/
def wait (at_ : Nat × Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => [at_]
  | first :: rest => if at_.1 ≤ first.1 then at_ :: first :: rest else first :: wait at_ rest

/-- The place of the next setter of a property, and the changes with the one that waits for it. -/
def waitForNext (p : Nat) (changes : List (Nat × Nat)) : List Setter → Nat → List (Nat × Nat)
  | [], _ => changes
  | (q, _) :: rest, i => if q = p then wait (i, p) changes else waitForNext p changes rest (i + 1)

/-- The places the element asks: the first change is told if its setter has a value, and waits for the next one if not. -/
def go : List Setter → Nat → List (Nat × Nat) → List Nat
  | [], _, _ => []
  | (_, _) :: _, _, [] => []
  | (_, has) :: rest, i, (at_, p) :: changes =>
    if at_ = i then i :: go rest (i + 1) (if has then changes else waitForNext p changes rest (i + 1)) else go rest (i + 1) ((at_, p) :: changes)

theorem places_are_of_the_rest (l : List Setter) : ∀ i given, ∀ x ∈ places l i given, i ≤ x.1 := by
  induction l with
  | nil => intro _ _ _ hx; simp [places] at hx
  | cons s rest ih =>
    intro i given x hx
    simp only [places] at hx
    split at hx
    · exact Nat.le_of_succ_le (ih _ _ x hx)
    · rcases List.mem_cons.1 hx with rfl | hx
      · exact Nat.le_refl _
      · exact Nat.le_of_succ_le (ih _ _ x hx)

theorem places_ask_who_is_given (l : List Setter) : ∀ i a b, (∀ p, p ∈ a ↔ p ∈ b) → places l i a = places l i b := by
  induction l with
  | nil => exact fun _ _ _ _ => rfl
  | cons s rest ih =>
    intro i a b same
    simp only [places, same]
    split
    · exact ih _ _ _ same
    · rw [ih _ (s.1 :: a) (s.1 :: b) (fun p => by simp [same])]

theorem the_first_waits_in_front (at_ : Nat × Nat) (l : List (Nat × Nat)) (h : ∀ x ∈ l, at_.1 ≤ x.1) : wait at_ l = at_ :: l := by
  cases l with
  | nil => rfl
  | cons x rest => simp [wait, h x List.mem_cons_self]

theorem a_later_one_waits_behind (p : Nat) (first : Nat × Nat) (changes : List (Nat × Nat)) (l : List Setter) :
    ∀ i, first.1 < i → waitForNext p (first :: changes) l i = first :: waitForNext p changes l i := by
  induction l with
  | nil => exact fun _ _ => rfl
  | cons s rest ih =>
    intro i h
    simp only [waitForNext]
    split
    · simp [wait, Nat.not_le.2 h]
    · exact ih _ (Nat.lt_succ_of_lt h)

/-- The changes of the rest with one that waits are those of a look to which nobody gave its property. -/
theorem waiting_is_not_given (p : Nat) (l : List Setter) : ∀ i given, p ∉ given → waitForNext p (places l i (p :: given)) l i = places l i given := by
  induction l with
  | nil => exact fun _ _ _ => rfl
  | cons s rest ih =>
    intro i given out
    by_cases same : s.1 = p
    · subst same
      simp only [waitForNext, places, List.mem_cons_self, out, ite_true, ite_false]
      exact the_first_waits_in_front _ _ (fun x hx => Nat.le_of_succ_le (places_are_of_the_rest rest _ _ x hx))
    · by_cases has : s.1 ∈ given
      · simp only [waitForNext, places, List.mem_cons, same, has, or_true, ite_true, ite_false]
        exact ih _ _ out
      · simp only [waitForNext, places, List.mem_cons, same, has, or_false, ite_false]
        rw [a_later_one_waits_behind _ _ _ _ _ (Nat.lt_succ_self i), places_ask_who_is_given rest (i + 1) (s.1 :: p :: given) (p :: s.1 :: given) (fun q => by simp only [List.mem_cons]; exact or_left_comm),
          ih (i + 1) (s.1 :: given) (fun h => (List.mem_cons.1 h).elim (fun e => same e.symm) out)]

theorem setters_are_asked_in_the_order_of_a_look (l : List Setter) : ∀ i given, go l i (places l i given) = look l i given := by
  induction l with
  | nil => exact fun _ _ => rfl
  | cons s rest ih =>
    intro i given
    obtain ⟨p, has⟩ := s
    by_cases out : p ∈ given
    · simp only [places, look, out, ite_true]
      cases more : places rest (i + 1) given with
      | nil => rw [← ih, more]; cases rest <;> rfl
      | cons x others =>
        have later := places_are_of_the_rest rest (i + 1) given x (by rw [more]; exact List.mem_cons_self)
        simp only [go, Nat.ne_of_gt later, ite_false]
        rw [← ih, more]
    · simp only [places, look, out, ite_false, go, ite_true]
      cases has with
      | true => simp only [ite_true]; rw [ih]
      | false =>
        simp only [Bool.false_eq_true, ite_false]
        rw [waiting_is_not_given p rest _ _ out, ih]

/-- Counterexample: all setters of the first property asked before the next property has its turn, as it was before. A source that gives a value later
then tells them in another order. -/
theorem one_property_after_the_other_is_another_order :
    let setters : List Setter := [(1, false), (2, false), (1, true), (2, true)]
    look setters 0 [] = [0, 1, 2, 3] ∧ [0, 2, 1, 3] ≠ look setters 0 [] := by decide

end FerroLean.Src.FerroUIBase.StyleAsking
