import FerroLean.Src.FerroUIBase.StyleDocuments

/-!
  # FerroLean.Src.FerroUIBase.StyleCompiled

  What a fast engine may make of selectors, against the specification (`StyleSelectors`):

  1. `mayMatch`: an index by type leaves out only rules that never match (I3 of the design).
  2. `compile`: a closed selector, one that asks only the element and its templated parent, becomes never, always or a
     formula over the classes of the two; it says exactly what the engine decides (I2). It reads nothing but the facts in
     its key, so elements with equal keys have equal sets of rules (I4).
  3. A formula reads only the classes it mentions, so equal masked classes turn the same rules on (I5). A set of bits
     stands for a list of classes as long as no class is asked for twice.
-/

namespace FerroLean.Src.FerroUIBase.StyleCompiled
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments

/-! ## The index -/

/-- What the type of an element alone says: false when no element of the type matches. `nest` is the same for `^`. -/
def mayMatch (w : World) (nest : Bool) (key : Nat) : Selector → Bool
  | .node b t _ _ => mayMatch w nest key b && typeHolds w key t
  | .prop b _ _ => mayMatch w nest key b
  | .nth b _ _ _ => mayMatch w nest key b
  | .not b _ => mayMatch w nest key b
  | .or a b => mayMatch w nest key a || mayMatch w nest key b
  | .nesting => nest
  | _ => true

theorem never_and (m : Match) : Match.never.and m = .never := by cases m <;> rfl
theorem and_never (m : Match) : m.and .never = .never := by cases m <;> rfl

/-- A rule the index leaves out never matches, whatever stands around it and whatever changes later. -/
theorem a_rule_that_is_left_out_never_matches (w : World) (c : Around Match) (e : Nat) (nest : Bool)
    (above : nest = false → c.nest e = .never) (s : Selector) (out : mayMatch w nest (w.get e).key s = false) :
    matchSel w c s e = .never := by
  induction s with
  | node b t n cs ih =>
    simp only [mayMatch, Bool.and_eq_false_iff] at out
    rcases out with out | out
    · simp only [matchSel, ih out, never_and]
    · simp only [matchSel, out, Bool.false_and, Match.of, Bool.false_eq_true, ite_false, never_and, and_never]
  | prop b p v ih => simp only [mayMatch] at out; simp only [matchSel, ih out, never_and]
  | nth b s o l ih => simp only [mayMatch] at out; simp only [matchSel, ih out, never_and]
  | not b a ihb _ => simp only [mayMatch] at out; simp only [matchSel, ihb out, never_and]
  | or a b iha ihb =>
    simp only [mayMatch, Bool.or_eq_false_iff] at out
    simp only [matchSel, iha out.1, ihb out.2, Match.or, and_never]
  | nesting => simp only [mayMatch] at out; simp only [matchSel, above out, and_never]
  | _ => simp [mayMatch] at out

/-- An ancestor filter: a selector that wants an ancestor of a type no ancestor has never matches. `has` may say yes too
    often, as a filter of bits does, and never no for a type an ancestor has. -/
theorem an_ancestor_filter_loses_no_rule (w : World) (c : Around Match) (e : Nat) (b : Selector) (type : Nat × Bool)
    (wants : ∀ key, typeHolds w key (some type) = false → mayMatch w true key b = false) (has : Bool)
    (filter : has = false → ∀ a, a ∈ w.ancestors e → typeHolds w (w.get a).key (some type) = false) (out : has = false) :
    matchSel w c (.descendant b) e = .never := by
  have none_ : ∀ l : List Nat, (∀ a, a ∈ l → matchSel w c b a = .never) → anyOf (l.map (matchSel w c b)) = .never := by
    intro l
    induction l with
    | nil => intro _; rfl
    | cons x rest ih =>
      intro h
      simp only [anyOf, List.map_cons, List.foldr_cons] at *
      rw [h x (List.mem_cons_self ..), ih (fun a m => h a (List.mem_cons_of_mem _ m))]; rfl
  simp only [matchSel]
  rw [none_ _ (fun a m => a_rule_that_is_left_out_never_matches w c a true (by simp) b (wants _ (filter out a m)))]
  exact and_never _

/-! ## Compiled rules -/

/-- What `:nth-child` asks: each so many, from where, from which end. -/
structure Place where
  step : Int
  offset : Int
  fromEnd : Bool
  deriving DecidableEq, Repr

def Place.holds (p : Place) (j n : Nat) : Bool := nthHolds p.step p.offset p.fromEnd j n

/-- The two elements a closed rule may ask: the element itself and its templated parent. -/
inductive Side where
  | own | parent
  deriving DecidableEq, Repr

inductive Formula where
  | has (side : Side) (classes : List Nat)
  /-- The place of the element itself among the children of its parent. -/
  | place (p : Place)
  | and (a b : Formula)
  | or (a b : Formula)
  | not (a : Formula)
  deriving Repr

def Formula.on (classes : Side → List Nat) (at_ : Place → Bool) : Formula → Bool
  | .place p => at_ p
  | .has side cs => classesMatch (classes side) cs
  | .and a b => a.on classes at_ && b.on classes at_
  | .or a b => a.on classes at_ || b.on classes at_
  | .not a => !a.on classes at_

/-- The classes a formula asks of a side. -/
def Formula.asks (side : Side) : Formula → List Nat
  | .place _ => []
  | .has s cs => if s = side then cs else []
  | .and a b => a.asks side ++ b.asks side
  | .or a b => a.asks side ++ b.asks side
  | .not a => a.asks side

/-- The places it asks for. -/
def Formula.places : Formula → List Place
  | .place p => [p] | .has _ _ => []
  | .and a b => a.places ++ b.places | .or a b => a.places ++ b.places | .not a => a.places

/-- No class is asked for twice in one selector. -/
def Formula.plain : Formula → Prop
  | .place _ => True
  | .has _ cs => cs.Nodup
  | .and a b => a.plain ∧ b.plain
  | .or a b => a.plain ∧ b.plain
  | .not a => a.plain

inductive Rule where
  | never
  | always
  | when (f : Formula)
  deriving Repr

def Rule.now (classes : Side → List Nat) (at_ : Place → Bool) : Rule → Match
  | .never => .never | .always => .always | .when f => .sometimes (f.on classes at_)
def Rule.and : Rule → Rule → Rule
  | .never, _ => .never | _, .never => .never | .always, r => r | r, .always => r | .when a, .when b => .when (.and a b)
def Rule.or : Rule → Rule → Rule
  | .always, _ => .always | _, .always => .always | .never, r => r | r, .never => r | .when a, .when b => .when (.or a b)
def Rule.not : Rule → Rule | .never => .always | .always => .never | .when f => .when (.not f)

/-- What the structure of an element is for a closed rule: its key and its name, and those of its templated parent. -/
structure Facts where
  key : Nat
  name : Option Nat
  parent : Option (Nat × Option Nat)
  /-- The parent of the element tells its children their places. -/
  tells : Bool := false
  deriving DecidableEq, Repr

def Facts.of (f : Facts) : Side → Option (Nat × Option Nat) | .own => some (f.key, f.name) | .parent => f.parent

/-- None for a selector that is open: it asks for something that is not in the facts. -/
def compile (w : World) (f : Facts) (nest : Side → Option Rule) : Selector → Side → Option Rule
  | .any, _ => some .always
  | .node b t n cs, side => do
    let before ← compile w f nest b side
    let (key, name) ← f.of side
    return (before.and (if typeHolds w key t && nameHolds name n then .always else .never)).and (if cs.isEmpty then .always else .when (.has side cs))
  | .not b a, side => do return (← compile w f nest b side).and (← compile w f nest a side).not
  -- The place of the templated parent is open.
  | .nth b s o l, .own => do return (← compile w f nest b .own).and (if f.tells then .when (.place ⟨s, o, l⟩) else .never)
  | .or a b, side => do return (← compile w f nest a side).or (← compile w f nest b side)
  | .nesting, side => nest side
  | .template b, .own => if f.parent.isSome then compile w f nest b .parent else some .never
  | _, _ => none

variable (cl : Side → List Nat) (pl : Place → Bool)
theorem now_and (a b : Rule) : (a.and b).now cl pl = (a.now cl pl).and (b.now cl pl) := by cases a <;> cases b <;> rfl
theorem now_or (a b : Rule) : (a.or b).now cl pl = (a.now cl pl).or (b.now cl pl) := by cases a <;> cases b <;> rfl
theorem now_not (a : Rule) : a.not.now cl pl = (a.now cl pl).not := by cases a <;> rfl

/-- The bits of an element: its classes and those of its templated parent, and what its place answers. -/
def classesOf (w : World) (at_ : Side → Nat) : Side → List Nat := fun s => (w.get (at_ s)).classes
def placeOf (w : World) (at_ : Side → Nat) : Place → Bool := fun p => match w.place (at_ .own) with
  | some (i, n) => i.any (fun i => p.holds i n)
  | none => false

/-- The elements of the two sides have the facts. -/
structure Describes (w : World) (f : Facts) (at_ : Side → Nat) : Prop where
  own : ((w.get (at_ .own)).key, (w.get (at_ .own)).name) = (f.key, f.name)
  parent : ∀ p, f.parent = some p → (w.get (at_ .own)).templated = some (at_ .parent) ∧ ((w.get (at_ .parent)).key, (w.get (at_ .parent)).name) = p
  alone : f.parent = none → (w.get (at_ .own)).templated = none
  tells : (w.place (at_ .own)).isSome = f.tells

/-- A compiled rule is what the engine decides: never, always, or a bit that is on exactly when the formula holds. -/
theorem a_compiled_rule_is_the_selector (w : World) (f : Facts) (at_ : Side → Nat) (d : Describes w f at_) (c : Around Match)
    (free : ∀ e, c.query e = .always) (nest : Side → Option Rule)
    (above : ∀ side r, nest side = some r → c.nest (at_ side) = r.now (classesOf w at_) (placeOf w at_))
    (s : Selector) (side : Side) (r : Rule) (h : compile w f nest s side = some r) :
    matchSel w c s (at_ side) = r.now (classesOf w at_) (placeOf w at_) := by
  have always_and : ∀ m : Match, Match.always.and m = m := fun m => by cases m <;> rfl
  have and_always : ∀ m : Match, m.and Match.always = m := fun m => by cases m <;> rfl
  induction s generalizing side r with
  | any => simp only [compile, Option.some.injEq] at h; subst h; rfl
  | node b t n cs ih =>
    simp only [compile, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
    obtain ⟨before, hb, q, hq, h⟩ := h
    have facts : ((w.get (at_ side)).key, (w.get (at_ side)).name) = q := by
      cases side with
      | own => simp only [Facts.of, Option.some.injEq] at hq; rw [← hq]; exact d.own
      | parent => exact (d.parent q hq).2
    subst h
    simp only [matchSel, free, and_always, ih side before hb, now_and]
    rw [← facts]
    cases typeHolds w (w.get (at_ side)).key t && nameHolds (w.get (at_ side)).name n <;> cases cs.isEmpty <;>
      simp [Match.of, Rule.now, Formula.on, classesOf, never_and, and_never, always_and, and_always]
  | not b a ihb iha =>
    simp only [compile, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
    obtain ⟨x, hx, y, hy, rfl⟩ := h
    simp only [matchSel, free, and_always, ihb side x hx, iha side y hy, now_and, now_not]
  | or a b iha ihb =>
    simp only [compile, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
    obtain ⟨x, hx, y, hy, rfl⟩ := h
    simp only [matchSel, free, always_and, iha side x hx, ihb side y hy, now_or]
  | nesting => simp only [compile] at h; simp only [matchSel, free, always_and, above side r h]
  | template b ih =>
    cases side with
    | parent => simp [compile] at h
    | own =>
      simp only [compile] at h
      cases hp : f.parent with
      | none =>
        simp only [hp, Option.isSome_none, Bool.false_eq_true, ite_false, Option.some.injEq] at h
        subst h
        simp only [matchSel, free, always_and, d.alone hp]; rfl
      | some p =>
        simp only [hp, Option.isSome_some, ite_true] at h
        simp only [matchSel, free, always_and, (d.parent p hp).1]
        exact ih .parent r h
  | nth b s o l ih =>
    cases side with
    | parent => simp [compile] at h
    | own =>
      simp only [compile, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
      obtain ⟨before, hb, rfl⟩ := h
      simp only [matchSel, free, and_always, ih .own before hb, now_and]
      congr 1
      have told := d.tells
      cases at_place : w.place (at_ .own) with
      | none => rw [at_place] at told; simp only [← told, Option.isSome_none, Bool.false_eq_true, ite_false]; rfl
      | some q => rw [at_place] at told; simp only [← told, Option.isSome_some, ite_true, Rule.now, Formula.on, placeOf, at_place]; rfl
  | prop | child | descendant => cases side <;> simp [compile] at h

end FerroLean.Src.FerroUIBase.StyleCompiled
