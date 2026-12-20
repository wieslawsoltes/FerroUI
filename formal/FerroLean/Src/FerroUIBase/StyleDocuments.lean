import FerroLean.Src.FerroUIBase.StyleSelectors

/-!
  # FerroLean.Src.FerroUIBase.StyleDocuments

  Which styles an element has and in which order (`StyledElement::apply_styles`, `apply_control_theme_visited`), and
  the value they give a property: the specification without a history. `StyleStore` has what current values add.

  The order: the theme of the element with the themes it is based on first, the nested styles of the theme of its
  templated parent, then the styles of every host from the outermost to the element itself, each document from its
  beginning with nested styles behind the one they are in. Rank goes first: a trigger before a style, and for the same
  priority the tree, the theme of the templated parent, the theme. Of equal ones the later wins.
-/

namespace FerroLean.Src.FerroUIBase.StyleDocuments
open FerroLean.Src.FerroUIBase.StyleSelectors

inductive Value where
  /-- The same for every element, and the same object. -/
  | plain (v : Int)
  /-- A binding to a source outside: it may have no value now, and every element has one of its own. -/
  | bound (source : Nat)
  /-- A template: every element gets an object of its own. -/
  | made (v : Int)
  deriving DecidableEq, Repr

abbrev Setters := List (Nat × Value)

/-- Styles that follow each other, with those nested in each: a document, or the list of a host. -/
inductive Doc where
  | done
  | style (id : Nat) (selector : Option Selector) (setters : Setters) (nested rest : Doc)
  /-- A container query, which a theme may have. -/
  | query (id : Nat) (ask : Query) (name : Option Nat) (setters : Setters) (nested rest : Doc)
  deriving Repr

def Doc.isDone : Doc → Bool | .done => true | _ => false

/-- One document after another. -/
def Doc.then : Doc → Doc → Doc
  | .done, d => d
  | .style id s v n r, d => .style id s v n (r.then d)
  | .query id q n v k r, d => .query id q n v k (r.then d)

def Doc.ids : Doc → List Nat
  | .done => []
  | .style id _ _ n r => id :: n.ids ++ r.ids
  | .query id _ _ v n r => (if v.isEmpty then [] else [id]) ++ n.ids ++ r.ids

/-- The styles whose own selector is an `or`: they share no frame. -/
def Doc.alternatives : Doc → List Nat
  | .done => []
  | .style id s _ n r => (match s with | some (.or _ _) => [id] | _ => []) ++ n.alternatives ++ r.alternatives
  | .query _ _ _ _ n r => n.alternatives ++ r.alternatives

/-- `has_setters_or_animations` of a list of styles: without any of them nothing is styled again. -/
def Doc.hasSetters : Doc → Bool
  | .done => false
  | .style _ _ v n r => !v.isEmpty || n.hasSetters || r.hasSetters
  | .query _ _ _ v n r => !v.isEmpty || n.hasSetters || r.hasSetters

structure Theme where
  id : Nat
  target : Nat
  basedOn : Option Nat := none
  setters : Setters := []
  nested : Doc := .done
  deriving Repr

/-- A style that matches an element, always or sometimes. -/
structure Hit where
  style : Nat
  when_ : Match
  setters : Setters
  deriving DecidableEq, Repr

def hitOf (id : Nat) (m : Match) (setters : Setters) : List Hit :=
  if setters.isEmpty || m == .never then [] else [⟨id, m, setters⟩]

/-- The hits of a document for an element. `host` is the element whose list it is; a style without a selector is for it
    alone. A nested style is asked for whether or not the one around it matches: only `^` ties them. -/
def hits (w : World) (host : Option Nat) (e : Nat) : Around Match → Doc → List Hit
  | _, .done => []
  | c, .style id selector setters nested rest =>
    let m := match selector with
      | some s => matchSel w c s e
      | none => Match.of (host == some e)
    hitOf id m setters
      ++ hits w host e ⟨match selector with | some s => matchSel w c s | none => fun _ => .never, fun _ => .always⟩ nested
      ++ hits w host e c rest
  | c, .query id ask name setters nested rest =>
    let asked := fun x => Match.sometimes (queryHolds w name x ask)
    -- A container has a frame also without setters, and it counts when the frames are taken off.
    (if nested.isDone then [] else [⟨id, asked e, setters⟩])
      ++ hits w host e ⟨c.nest, asked⟩ nested
      ++ hits w host e c rest

def outside : Around Match := ⟨fun _ => .never, fun _ => .always⟩

/-- A theme and those it is based on, the base first; one that is based on itself is taken once. -/
def lineOf (themes : List Theme) : Nat → List Nat → Nat → List Theme
  | 0, _, _ => []
  | fuel + 1, seen, id => if seen.contains id then [] else match themes.find? (·.id == id) with
    | none => []
    | some t => (match t.basedOn with | some b => lineOf themes fuel (id :: seen) b | none => []) ++ [t]

/-- What a theme gives: its own setters only to the element it is the theme of, nested styles also to the parts of its template. -/
def themeHits (w : World) (themes : List Theme) (own : Bool) (e id : Nat) : List Hit :=
  (lineOf themes (themes.length + 1) [] id).flatMap (fun t =>
    let target := fun x => Match.of (w.derives (w.get x).key t.target)
    (if own then hitOf t.id (target e) t.setters else []) ++ hits w none e ⟨target, fun _ => .always⟩ t.nested)

/-- The rank of a frame (`FramePriority`): trigger 1 or style 3, then where it comes from. The lower one wins. -/
def rankOf (m : Match) (kind : Nat) : Nat := (if m == .always then 3 else 1) * 3 + kind

structure Frame where
  style : Nat
  rank : Nat
  kind : Nat
  on : Bool
  setters : Setters
  deriving DecidableEq, Repr

def frameOf (kind : Nat) (h : Hit) : Frame := ⟨h.style, rankOf h.when_ kind, kind, h.when_.truth, h.setters⟩

/-- What a tree is styled with. -/
structure Styling where
  themes : List Theme
  /-- The theme of an element, set or found as a resource. -/
  themeOf : Nat → Option Nat
  /-- The styles an element has in its own list. -/
  stylesOf : Nat → Doc

def ofKind (w : World) (s : Styling) (e kind : Nat) : List Frame :=
  (match kind with
  | 2 => ((s.themeOf e).map (themeHits w s.themes true e)).getD []
  | 1 => (((w.get e).templated.bind s.themeOf).map (themeHits w s.themes false e)).getD []
  | _ => (e :: w.ancestors e).reverse.flatMap (fun h => hits w (some h) e outside (s.stylesOf h))).map (frameOf kind)

/-- The frames of an element in the order they are added. -/
def framesOf (w : World) (s : Styling) (e : Nat) : List Frame := ofKind w s e 2 ++ ofKind w s e 1 ++ ofKind w s e 0

/-- `insert_frame`: behind all that are weaker or equal. -/
def add (f : Frame) : List Frame → List Frame
  | [] => [f]
  | g :: rest => if f.rank ≤ g.rank then g :: add f rest else f :: g :: rest
/-- From the weakest to the strongest. -/
def ordered (frames : List Frame) : List Frame := frames.foldl (fun l f => add f l) []

/-- The value a source gives now. -/
abbrev Sources := Nat → Option Int
def given (src : Sources) : Value → Option Int | .plain v => some v | .made v => some v | .bound s => src s
def Frame.gives (src : Sources) (f : Frame) (p : Nat) : Option Int :=
  if f.on then (f.setters.lookup p).bind (given src) else none

/-- The winner: the strongest frame that is on and has a value for the property, and its priority. -/
def winner (src : Sources) (p : Nat) (frames : List Frame) : Option (Int × Nat) :=
  (ordered frames).reverse.findSome? (fun f => (f.gives src p).map (fun v => (v, f.rank / 3)))

/-- The specification of a value that nobody set: what the styles give. -/
def styled (w : World) (s : Styling) (src : Sources) (e p : Nat) : Option (Int × Nat) := winner src p (framesOf w s e)

theorem add_has (f g : Frame) (l : List Frame) : g ∈ add f l ↔ g = f ∨ g ∈ l := by
  induction l with
  | nil => simp [add]
  | cons x rest ih =>
    unfold add; split
    · simp only [List.mem_cons, ih]; constructor
      · rintro (h | h | h) <;> simp [h]
      · rintro (h | h | h) <;> simp [h]
    · simp

theorem ordered_has (frames : List Frame) (g : Frame) : g ∈ ordered frames ↔ g ∈ frames := by
  suffices ∀ l, g ∈ frames.foldl (fun l f => add f l) l ↔ g ∈ l ∨ g ∈ frames by simpa [ordered] using this []
  induction frames with
  | nil => simp
  | cons f rest ih =>
    intro l
    simp only [List.foldl_cons, ih, add_has, List.mem_cons]
    constructor
    · rintro ((h | h) | h) <;> simp [h]
    · rintro (h | h | h) <;> simp [h]

/-- Nothing is invented and nothing is lost: there is a value exactly when some matching style that is on has one. -/
theorem a_value_comes_from_a_style_that_is_on (src : Sources) (p : Nat) (frames : List Frame) :
    (winner src p frames).isSome = true ↔ ∃ f, f ∈ frames ∧ (f.gives src p).isSome = true := by
  unfold winner
  rw [List.findSome?_isSome_iff]
  constructor
  · rintro ⟨f, hf, h⟩
    exact ⟨f, (ordered_has frames f).mp (List.mem_reverse.mp hf), by simpa using h⟩
  · rintro ⟨f, hf, h⟩
    exact ⟨f, List.mem_reverse.mpr ((ordered_has frames f).mpr hf), by simpa using h⟩

end FerroLean.Src.FerroUIBase.StyleDocuments
