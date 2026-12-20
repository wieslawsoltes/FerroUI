/-!
  # FerroLean.Src.FerroUIBase.StyleSelectors

  What a selector of a style says (`src/FerroUI.Base/styling`), as the specification every engine for styles has to
  meet. `holds` is the meaning: whether an element is selected now. `matchSel` is what an engine may decide once, when
  an element is styled: never, always, or sometimes, which depends on classes, properties, places among the children and
  sizes, and whose bit follows them. The priority of a style depends on that: a style that matches sometimes is a
  trigger, also while its bit is on, and one that matches always is not.
-/

namespace FerroLean.Src.FerroUIBase.StyleSelectors

/-- `Container.Sizing`: which sizes of the element queries may ask. -/
structure Box where
  name : Option Nat := none
  hasWidth : Bool := false
  hasHeight : Bool := false
  width : Int := 0
  height : Int := 0
  deriving Repr

structure Element where
  /-- The style key: the class it is styled as. -/
  key : Nat
  name : Option Nat := none
  classes : List Nat := []
  /-- The logical parent, which is also the one whose styles and values come down. -/
  parent : Option Nat := none
  templated : Option Nat := none
  /-- Whether it tells its children their places (`IChildIndexProvider`). -/
  tells : Bool := false
  kids : List Nat := []
  box : Option Box := none
  deriving Repr, Inhabited

structure World where
  /-- The class each class derives from. -/
  base : List (Option Nat)
  elements : List Element
  /-- The value of a property of an element: selectors may ask for it. -/
  prop : Nat → Nat → Int
  /-- The elements as they are shown, for the query of a container, where `elements` has the parents of before. -/
  shown : Option (List Element) := none

def World.get (w : World) (e : Nat) : Element := w.elements.getD e default

/-- The classes from `t` upwards, itself first. -/
def World.lineage (w : World) : Nat → Nat → List Nat
  | 0, _ => []
  | fuel + 1, t => t :: match w.base.getD t none with
    | some b => w.lineage fuel b
    | none => []

def World.derives (w : World) (t of_ : Nat) : Bool := (w.lineage w.base.length t).contains of_

/-- The logical ancestors of an element, the nearest first. -/
def World.above (w : World) : Nat → Nat → List Nat
  | 0, _ => []
  | fuel + 1, e => match (w.get e).parent with
    | some p => p :: w.above fuel p
    | none => []

def World.ancestors (w : World) (e : Nat) : List Nat := w.above w.elements.length e

/-- `StyleClassActivator::are_classes_matching`: a class that is asked for twice is never there twice. -/
def classesMatch (has asked : List Nat) : Bool := decide (asked.length ≤ (has.filter asked.contains).length)

/-- `NthChildSelector::evaluate_index`: places count from one, from the start or from the end. -/
def nthHolds (step offset : Int) (fromEnd : Bool) (index count : Nat) : Bool :=
  let diff := (if fromEnd then (count : Int) - index else index + 1) - offset
  diff == 0 || (diff.sign == step.sign && diff.tmod step == 0)

/-- The place of an element among the children of a parent that tells it. -/
def World.place (w : World) (e : Nat) : Option (Option Nat × Nat) := match (w.get e).parent with
  | some p => if (w.get p).tells then some ((w.get p).kids.idxOf? e, (w.get p).kids.length) else none
  | none => none

inductive Query where
  /-- `op`: 0 =, 1 <, 2 >, 3 ≤, 4 ≥. -/
  | width (op : Nat) (value : Int)
  | height (op : Nat) (value : Int)
  | and (a b : Query)
  | or (a b : Query)
  deriving Repr

def compare (op : Nat) (a b : Int) : Bool := match op with
  | 0 => a == b | 1 => decide (a < b) | 2 => decide (a > b) | 3 => decide (a ≤ b) | _ => decide (a ≥ b)

/-- `get_container`: the nearest ancestor with the name, or without a name the nearest one that has a size to ask. -/
def World.container (w : World) (name : Option Nat) (e : Nat) : Option Box :=
  let w := { w with elements := w.shown.getD w.elements }
  (w.ancestors e).findSome? (fun a => (w.get a).box.bind (fun b => match name with
    | none => if b.hasWidth || b.hasHeight then some b else none
    | some _ => if b.name == name then some b else none))

def queryHolds (w : World) (name : Option Nat) (e : Nat) : Query → Bool
  | .width op v => (w.container name e).any (fun b => b.hasWidth && compare op b.width v)
  | .height op v => (w.container name e).any (fun b => b.hasHeight && compare op b.height v)
  | .and a b => queryHolds w name e a && queryHolds w name e b
  | .or a b => queryHolds w name e a || queryHolds w name e b

/-- A selector as the engine has it, from the left: `before` is what comes before this part of it. -/
inductive Selector where
  /-- Nothing before. -/
  | any
  /-- A type (with `true` that one alone, else also what derives from it), a name, classes. -/
  | node (before : Selector) (type : Option (Nat × Bool)) (name : Option Nat) (classes : List Nat)
  | prop (before : Selector) (property : Nat) (value : Int)
  | nth (before : Selector) (step offset : Int) (fromEnd : Bool)
  | not (before : Selector) (argument : Selector)
  | or (a b : Selector)
  /-- `^`: what the parent of the style selects. -/
  | nesting
  | child (of_ : Selector)
  | descendant (of_ : Selector)
  | template (of_ : Selector)
  deriving Repr

/-- What a style has from its parents: what `^` stands for, and the query of a container around it. -/
structure Around (α : Type) where
  nest : Nat → α
  query : Nat → α

def typeHolds (w : World) (key : Nat) : Option (Nat × Bool) → Bool
  | none => true
  | some (t, exact) => if exact then key == t else w.derives key t
def nameHolds (has : Option Nat) (asked : Option Nat) : Bool := asked.isNone || has == asked

/-- The meaning of a selector: whether the element is selected. The query of a container is asked anew for each element
    the selector looks at, also for ancestors. -/
def holds (w : World) (c : Around Bool) : Selector → Nat → Bool
  | .any, _ => true
  | .node b t n cs, e => holds w c b e && c.query e &&
      (typeHolds w (w.get e).key t && nameHolds (w.get e).name n && (cs.isEmpty || classesMatch (w.get e).classes cs))
  | .prop b p v, e => holds w c b e && c.query e && w.prop e p == v
  | .nth b s o l, e => holds w c b e && c.query e && (match w.place e with
      | some (some i, n) => nthHolds s o l i n
      | _ => false)
  | .not b a, e => holds w c b e && c.query e && !holds w c a e
  | .or a b, e => c.query e && (holds w c a e || holds w c b e)
  | .nesting, e => c.query e && c.nest e
  | .child b, e => c.query e && (match (w.get e).parent with
      | some p => holds w c b p
      | none => false)
  | .descendant b, e => c.query e && (w.ancestors e).any (fun a => holds w c b a)
  | .template b, e => c.query e && (match (w.get e).templated with
      | some p => holds w c b p
      | none => false)

/-- `SelectorMatch`, without what only says when to look again. -/
inductive Match where
  | never
  | sometimes (on : Bool)
  | always
  deriving DecidableEq, Repr

def Match.truth : Match → Bool | .never => false | .sometimes b => b | .always => true
def Match.and : Match → Match → Match
  | .never, _ => .never | _, .never => .never
  | .always, m => m | m, .always => m
  | .sometimes a, .sometimes b => .sometimes (a && b)
def Match.or : Match → Match → Match
  | .always, _ => .always | _, .always => .always
  | .never, m => m | m, .never => m
  | .sometimes a, .sometimes b => .sometimes (a || b)
def Match.not : Match → Match | .never => .always | .always => .never | .sometimes b => .sometimes (!b)
def Match.of (b : Bool) : Match := if b then .always else .never
def anyOf (ms : List Match) : Match := ms.foldr Match.or .never

/-- What the engine decides when it styles an element (`Selector::match_`). -/
def matchSel (w : World) (c : Around Match) : Selector → Nat → Match
  | .any, _ => .always
  | .node b t n cs, e => ((matchSel w c b e).and (c.query e)).and
      ((Match.of (typeHolds w (w.get e).key t && nameHolds (w.get e).name n)).and
        (if cs.isEmpty then .always else .sometimes (classesMatch (w.get e).classes cs)))
  | .prop b p v, e => ((matchSel w c b e).and (c.query e)).and (.sometimes (w.prop e p == v))
  | .nth b s o l, e => ((matchSel w c b e).and (c.query e)).and (match w.place e with
      | some (i, n) => .sometimes (i.any (fun i => nthHolds s o l i n))
      | none => .never)
  | .not b a, e => ((matchSel w c b e).and (c.query e)).and (matchSel w c a e).not
  | .or a b, e => (c.query e).and ((matchSel w c a e).or (matchSel w c b e))
  | .nesting, e => (c.query e).and (c.nest e)
  | .child b, e => (c.query e).and (match (w.get e).parent with
      | some p => matchSel w c b p
      | none => .never)
  | .descendant b, e => (c.query e).and (anyOf ((w.ancestors e).map (fun a => matchSel w c b a)))
  | .template b, e => (c.query e).and (match (w.get e).templated with
      | some p => matchSel w c b p
      | none => .never)

theorem truth_of_and (a b : Match) : (a.and b).truth = (a.truth && b.truth) := by cases a <;> cases b <;> simp [Match.and, Match.truth]
theorem truth_of_or (a b : Match) : (a.or b).truth = (a.truth || b.truth) := by cases a <;> cases b <;> simp [Match.or, Match.truth]
theorem truth_of_not (a : Match) : a.not.truth = !a.truth := by cases a <;> simp [Match.not, Match.truth]
theorem truth_of_bool (b : Bool) : (Match.of b).truth = b := by cases b <;> rfl
theorem truth_of_any (ms : List Match) : (anyOf ms).truth = ms.any Match.truth := by
  induction ms with
  | nil => rfl
  | cons m rest ih => simp only [anyOf, List.foldr_cons, List.any_cons] at *; rw [truth_of_or, ih]

/-- The bit of a match is the meaning of the selector, for every kind of selector and every tree. -/
theorem the_bit_is_the_meaning (w : World) (c : Around Match) (d : Around Bool) (nest : ∀ e, (c.nest e).truth = d.nest e)
    (query : ∀ e, (c.query e).truth = d.query e) (s : Selector) (e : Nat) : (matchSel w c s e).truth = holds w d s e := by
  induction s generalizing e with
  | any => rfl
  | node b t n cs ih =>
    simp only [matchSel, holds, truth_of_and, truth_of_bool, ih, query]
    cases cs.isEmpty <;> simp [Match.truth]
  | prop b p v ih => simp only [matchSel, holds, truth_of_and, ih, query]; rfl
  | nth b s o l ih =>
    simp only [matchSel, holds, truth_of_and, ih, query]
    cases w.place e with
    | none => rfl
    | some q => obtain ⟨i, n⟩ := q; cases i <;> rfl
  | not b a ihb iha => simp only [matchSel, holds, truth_of_and, truth_of_not, ihb, iha, query]
  | or a b iha ihb => simp only [matchSel, holds, truth_of_and, truth_of_or, iha, ihb, query]
  | nesting => simp only [matchSel, holds, truth_of_and, nest, query]
  | child b ih =>
    simp only [matchSel, holds, truth_of_and, query]
    cases (w.get e).parent with
    | none => rfl
    | some p => simp only [ih]
  | descendant b ih =>
    simp only [matchSel, holds, truth_of_and, truth_of_any, query, List.any_map]
    congr 1
    exact congrArg (fun f => (w.ancestors e).any f) (funext fun a => ih a)
  | template b ih =>
    simp only [matchSel, holds, truth_of_and, query]
    cases (w.get e).templated with
    | none => rfl
    | some p => simp only [ih]

end FerroLean.Src.FerroUIBase.StyleSelectors
