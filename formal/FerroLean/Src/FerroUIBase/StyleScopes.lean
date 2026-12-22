/-!
  # FerroLean.Src.FerroUIBase.StyleScopes

  The resources that setters look up, as values that elements share (`styling/engine/scope.rs`, and `Resources` of
  `styling/engine/set.rs`). A set of rules has forms: each has a place for every setter of a resource, empty until a state
  first asks for it, and then filled with what the element that asked finds. The laws say that an element with a form has
  what it finds itself, that filling keeps this for all that find the same, and that the number of filled places says
  whether it has to be looked at again.
-/

namespace FerroLean.Src.FerroUIBase.StyleScopes

/-- The values of a form, by the places of the setters of resources. -/
abbrev Form := List (Option Int)

/-- What an element finds for the setter at a place (`StyleSet::look_up`). -/
abbrev Finds := Nat → Int

def value : Form → Nat → Option Int
  | [], _ => none
  | a :: _, 0 => a
  | _ :: l, p + 1 => value l p

/-- `StyleSet::give`: a place is filled once. -/
def give : Form → Nat → Int → Form
  | [], _, _ => []
  | a :: l, 0, v => some (a.getD v) :: l
  | a :: l, p + 1, v => a :: give l p v

/-- `StyleSet::has_what`: every value of the form is what the element finds. -/
def Has (form : Form) (finds : Finds) : Prop := ∀ p v, value form p = some v → finds p = v

/-- `Resources::known`. -/
def known : Form → Nat
  | [] => 0
  | none :: l => known l
  | some _ :: l => known l + 1

/-- The second form is the first with more places filled. -/
inductive Grows : Form → Form → Prop
  | nil : Grows [] []
  | same (a : Option Int) {l m : Form} : Grows l m → Grows (a :: l) (a :: m)
  | filled (v : Int) {l m : Form} : Grows l m → Grows (none :: l) (some v :: m)

theorem grows_refl : ∀ form : Form, Grows form form
  | [] => .nil
  | a :: l => .same a (grows_refl l)

theorem giving_grows : ∀ (form : Form) (p : Nat) (v : Int), Grows form (give form p v)
  | [], _, _ => .nil
  | none :: l, 0, v => .filled v (grows_refl l)
  | some w :: l, 0, _ => .same (some w) (grows_refl l)
  | a :: l, p + 1, v => .same a (giving_grows l p v)

/-- An element fills a place with what it finds: the form still has what it finds, at every place. -/
theorem filling_keeps_what_the_element_finds :
    ∀ (form : Form) (p : Nat) (finds : Finds), Has form finds → Has (give form p (finds p)) finds := by
  intro form
  induction form with
  | nil => intro p finds h; exact h
  | cons a l ih =>
    intro p finds h q v e
    cases p with
    | zero =>
      cases q with
      | zero =>
        cases a with
        | none => simpa [give, value] using e
        | some w => exact h 0 v (by simpa [give, value] using e)
      | succ q => exact h (q + 1) v (by simpa [give, value] using e)
    | succ p =>
      cases q with
      | zero => exact h 0 v (by simpa [give, value] using e)
      | succ q =>
        refine ih p (fun n => finds (n + 1)) (fun n w x => h (n + 1) w (by simpa [value] using x)) q v ?_
        simpa [give, value] using e

theorem known_grows {before after : Form} (h : Grows before after) : known before ≤ known after := by
  induction h with
  | nil => exact Nat.le_refl _
  | same a _ ih => cases a <;> simp only [known] <;> omega
  | filled v _ ih => simp only [known]; omega

theorem as_many_values_are_the_same_values {before after : Form} (h : Grows before after) (count : known before = known after) :
    before = after := by
  induction h with
  | nil => rfl
  | same a _ ih =>
    cases a with
    | none => simp only [known] at count; rw [ih count]
    | some v => simp only [known] at count; rw [ih (by omega)]
  | filled v h _ =>
    have := known_grows h
    simp only [known] at count
    omega

/-- `Form::seen`: a scope has seen that its elements find what the form has. While the form has as many values, they do. -/
theorem a_form_with_as_many_values_is_still_right {before after : Form} (finds : Finds) (seen : Has before finds)
    (h : Grows before after) (count : known before = known after) : Has after finds :=
  as_many_values_are_the_same_values h count ▸ seen

/-- Why the number is asked: elements of another scope may have the same form, and fill a place with what these do not
find. -/
theorem a_form_that_others_filled_may_be_wrong :
    ∃ (form : Form) (finds others : Finds) (p : Nat),
      Has form finds ∧ Has form others ∧ ¬ Has (give form p (others p)) finds := by
  refine ⟨[none], fun _ => 0, fun _ => 1, 0, ?_, ?_, ?_⟩
  · intro q v e
    cases q <;> simp [value] at e
  · intro q v e
    cases q <;> simp [value] at e
  · intro h
    have : (0 : Int) = 1 := h 0 1 rfl
    exact absurd this (by decide)

/-! ## What a state gives -/

/-- What a rule that is on has for a property. -/
inductive Entry where
  /-- A value for every element. -/
  | fixed (v : Int)
  /-- Something each element makes, looked at before what is weaker. -/
  | own
  /-- The resource of the setter at a place. -/
  | resource (place : Nat)

/-- The value a state gives a property, from the strongest rule down. -/
def winner (given : Nat → Option Int) : List Entry → Option Int
  | [] => none
  | .fixed v :: _ => some v
  | .own :: rest => winner given rest
  | .resource p :: _ => given p

/-- The place that this asks for. -/
def asked : List Entry → Option Nat
  | [] => none
  | .fixed _ :: _ => none
  | .own :: rest => asked rest
  | .resource p :: _ => some p

/-- `StyleSet::look_up_for`: the places are looked up for one element, those that are filled stay. -/
def lookUp (finds : Finds) (form : Form) (places : List Nat) : Form :=
  places.foldl (fun form p => give form p (finds p)) form

theorem looking_up_keeps_what_the_element_finds (finds : Finds) (places : List Nat) :
    ∀ form : Form, Has form finds → Has (lookUp finds form places) finds := by
  induction places with
  | nil => intro form h; exact h
  | cons p rest ih => intro form h; exact ih _ (filling_keeps_what_the_element_finds form p finds h)

theorem giving_keeps_the_places (form : Form) : ∀ (p : Nat) (v : Int), (give form p v).length = form.length := by
  induction form with
  | nil => intro p v; rfl
  | cons a l ih =>
    intro p v
    cases p with
    | zero => simp [give]
    | succ p => simp [give, ih]

theorem what_is_given_is_there (form : Form) : ∀ (p : Nat) (v : Int), p < form.length → (value (give form p v) p).isSome := by
  induction form with
  | nil => intro p v h; simp at h
  | cons a l ih =>
    intro p v h
    cases p with
    | zero => simp [give, value]
    | succ p => simpa [give, value] using ih p v (by simpa using h)

theorem what_is_there_stays (form : Form) :
    ∀ (p q : Nat) (v : Int), (value form q).isSome → (value (give form p v) q).isSome := by
  induction form with
  | nil => intro p q v h; exact h
  | cons a l ih =>
    intro p q v h
    cases p with
    | zero =>
      cases q with
      | zero => simp [give, value]
      | succ q => simpa [give, value] using h
    | succ p =>
      cases q with
      | zero => simpa [give, value] using h
      | succ q => simpa [give, value] using ih p q v (by simpa [value] using h)

theorem what_is_there_stays_there (finds : Finds) (q : Nat) (places : List Nat) :
    ∀ form : Form, (value form q).isSome → (value (lookUp finds form places) q).isSome := by
  induction places with
  | nil => intro form h; exact h
  | cons p rest ih => intro form h; exact ih _ (what_is_there_stays form p q (finds p) h)

theorem all_that_is_asked_for_is_there (finds : Finds) (q : Nat) (places : List Nat) :
    ∀ form : Form, q ∈ places → q < form.length → (value (lookUp finds form places) q).isSome := by
  induction places with
  | nil => intro form h _; cases h
  | cons p rest ih =>
    intro form h inside
    rcases List.mem_cons.mp h with e | h
    · subst e
      exact what_is_there_stays_there finds q rest _ (what_is_given_is_there form q (finds q) inside)
    · exact ih _ h (by rw [giving_keeps_the_places]; exact inside)

/-- The law of the forms: a state of a form, once what it asks for is looked up, gives an element for every property the
value of its own lookups. -/
theorem a_state_gives_what_the_element_finds (finds : Finds) (form : Form) (has : Has form finds)
    (properties : List (List Entry)) (inside : ∀ entries ∈ properties, ∀ p, asked entries = some p → p < form.length) :
    ∀ entries ∈ properties,
      winner (value (lookUp finds form (properties.filterMap asked))) entries = winner (fun p => some (finds p)) entries := by
  intro entries of
  have agrees := looking_up_keeps_what_the_element_finds finds (properties.filterMap asked) form has
  have there : ∀ p, asked entries = some p → (value (lookUp finds form (properties.filterMap asked)) p).isSome := by
    intro p e
    exact all_that_is_asked_for_is_there finds p _ form (List.mem_filterMap.mpr ⟨entries, of, e⟩) (inside entries of p e)
  generalize lookUp finds form (properties.filterMap asked) = after at agrees there ⊢
  clear of inside has
  induction entries with
  | nil => rfl
  | cons entry rest ih =>
    cases entry with
    | fixed v => rfl
    | own => exact ih there
    | resource p =>
      obtain ⟨v, e⟩ := Option.isSome_iff_exists.mp (there p rfl)
      show value after p = some (finds p)
      rw [e, agrees p v e]

end FerroLean.Src.FerroUIBase.StyleScopes
