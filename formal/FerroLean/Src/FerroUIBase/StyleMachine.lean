import FerroLean.Src.FerroUIBase.StyleStore

/-!
  # FerroLean.Src.FerroUIBase.StyleMachine

  A tree with its styles and all that can happen to it: the specification of an engine for styles as a machine that runs.
  Its vectors are replayed against the engine (`formal/style_vectors.txt`, `src/FerroUI.Base/styling/spec_tests.rs`).

  An element gets its styles when it comes into the tree, its parent first, and again when they are applied after they
  were taken from it (`apply_styling`). In between a change of a class, a property, a place or a size turns frames on
  and off at once (`settle`).
-/

namespace FerroLean.Src.FerroUIBase.StyleMachine
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore

structure Machine where
  base : List (Option Nat)
  elements : List Element
  themes : List Theme := []
  /-- The theme of each element, and the styles in its own list. -/
  themeOf : List (Option Nat) := []
  stylesOf : List (List Doc) := []
  defaults : List Int := []
  sources : List (Option Int) := []
  stores : List Store := []
  /-- The kinds of frames each element has now; those that are not in it are added when styles are applied. -/
  applied : List (List Nat) := []
  serial : Nat := 1
  /-- As upstream: the styles, with the kind of their frame, that have a frame which any element gets. -/
  shared : List (Nat × Nat) := []
  asUpstream : Bool := false
  deriving Repr

variable (m : Machine)

def Machine.store (e : Nat) : Store := m.stores.getD e {}
def Machine.default_ (p : Nat) : Int := m.defaults.getD p 0
def Machine.value (e p : Nat) : Int := (m.store e).valueOf m.default_ p
def Machine.src : Sources := fun s => m.sources.getD s none
def Machine.world : World := { base := m.base, elements := m.elements, prop := fun e p => m.value e p }
def Machine.styling : Styling := ⟨m.themes, fun e => m.themeOf.getD e none, fun e => (m.stylesOf.getD e []).foldr Doc.then .done⟩
def Machine.withStore (e : Nat) (f : Store → Store) : Machine := { m with stores := m.stores.modify e f }
def Machine.withElement (e : Nat) (f : Element → Element) : Machine := { m with elements := m.elements.modify e f }
def Machine.lookAll (e : Nat) : Machine := m.withStore e (StyleStore.lookAll m.default_ m.src none)

/-- An element with all below it, itself first. -/
def Machine.below : Nat → Nat → List Nat
  | 0, _ => []
  | fuel + 1, e => e :: (m.world.get e).kids.flatMap (Machine.below fuel)
def Machine.family (e : Nat) : List Nat := m.below m.elements.length e

/-- As upstream (`StyleBase.Attach`): the first element that a style matches without a condition leaves a frame behind, if
    all of the setters are plain. Every later element gets that one, which is always on, also where the style has a
    condition for it: below an `or`, or with a `:not` of a type and a class, what is a condition for one element is none
    for another. Only a style whose own selector is an `or` does not share. So it matters who was styled first. FerroUI
    does not do so (`docs/porting/DEVIATIONS.md`): a frame is shared only between elements for which it has no condition. -/
def share (apart : List Nat) : List (Nat × Nat) → List Frame → List Frame × List (Nat × Nat)
  | known, [] => ([], known)
  | known, f :: rest =>
    if apart.contains f.style then let (out, known) := share apart known rest; (f :: out, known)
    else if known.contains (f.style, f.kind) then let (out, known) := share apart known rest; ({ f with rank := 9 + f.kind, on := true } :: out, known)
    else
      let leaves := f.rank / 3 = 3 ∧ f.setters.all (fun x => x.2 matches .plain _)
      let (out, known) := share apart (if leaves then known ++ [(f.style, f.kind)] else known) rest
      (f :: out, known)
def Machine.sharing (fs : List Frame) : List Frame × List (Nat × Nat) :=
  if m.asUpstream then share ((m.stylesOf.flatten.flatMap Doc.alternatives) ++ m.themes.flatMap (·.nested.alternatives)) m.shared fs else (fs, m.shared)

/-- `apply_styling`: the kinds it has not, the theme first, and one look at the end. -/
def Machine.apply (e : Nat) (coming : Option Nat := none) : Machine :=
  -- A child is styled when it has its parent, before it is shown: until then no query finds a container above it.
  let shown := m.elements.zipIdx.map (fun (x, i) => if some i = coming then none else x.parent)
  let world := { m.world with shown := some (m.elements.zipIdx.map (fun (x, i) => { x with parent := shown.getD i none })) }
  let missing := [2, 1, 0].filter (fun k => !(m.applied.getD e []).contains k)
  let (found, shared) := m.sharing (missing.flatMap (ofKind world m.styling e))
  let frames := ordered found
  -- The look asks the strongest first, and a frame listens from then on: so it hears of a change before the weaker ones.
  let lives := frames.zipIdx.map (fun (f, i) => ({ frame := f, serial := m.serial + (frames.length - 1 - i), parents := m.elements.map (·.parent), shown } : Live))
  let after := { m with shared, serial := m.serial + lives.length, applied := m.applied.set e [2, 1, 0] }
  if lives.isEmpty then after else
    (after.withStore e (fun s => { s with frames := lives.foldl (fun l f => addLive f l) s.frames })).lookAll e

/-- Frames that go: their values go with them at once. -/
def Machine.takeOff (e : Nat) (which : Frame → Bool) : Machine :=
  if (m.store e).frames.any (fun l => which l.frame) then
    (m.withStore e (fun s =>
      let stay := s.frames.filter (fun l => !which l.frame)
      { s with frames := stay, listening := s.listening.filter (fun x => stay.any (·.serial == x.made)) })).lookAll e
  else m
def Machine.forget (e kind : Nat) : Machine :=
  let after := m.takeOff e (·.kind == kind)
  { after with applied := after.applied.modify e (·.filter (· != kind)) }

/-- Whether a frame is on now. One without a condition always is. -/
def Machine.isOn (e : Nat) (l : Live) : Bool :=
  let of_ := fun (parents : List (Option Nat)) => m.elements.zipIdx.map (fun (x, i) => { x with parent := (parents[i]?).getD x.parent })
  let world := { m.world with elements := of_ l.parents, shown := some (of_ l.shown) }
  l.frame.rank / 3 == 3 || (((ofKind world m.styling e l.frame.kind).find? (·.style == l.frame.style)).map (·.on)).getD l.frame.on

def older (l : Live) : List Live → List Live
  | [] => [l]
  | x :: rest => if l.serial ≤ x.serial then l :: x :: rest else x :: older l rest

/-- The frames of an element that are not what their selectors say any more are turned, in the order in which they began to listen. -/
def Machine.turn (e : Nat) : Machine :=
  let frames := (m.store e).frames
  let changed := (frames.filter (fun l => m.isOn e l != l.frame.on)).foldr older []
  if changed.isEmpty then m else
    let after := m.withStore e (fun s => { s with frames := s.frames.map (fun l => { l with frame := { l.frame with on := m.isOn e l } }) })
    changed.foldl (fun m l => m.withStore e (turned m.default_ m.src l.frame)) after

/-- Values that change can turn more frames, of other elements too. -/
def Machine.settle : Nat → Machine → Machine
  | 0, m => m
  | fuel + 1, m =>
    let after := (List.range m.elements.length).foldl (fun m e => m.turn e) m
    if after.stores.map (·.frames.map (·.frame.on)) == m.stores.map (·.frames.map (·.frame.on)) then after else settle fuel after

inductive Event where
  /-- The tree is shown, or an element comes at a place among the children of another. -/
  | enter (e : Nat)
  | insert (parent at_ e : Nat)
  | leave (e : Nat)
  | addClass (e c : Nat)
  | removeClass (e c : Nat)
  | set (e p : Nat) (v : Int)
  | current (e p : Nat) (v : Int)
  | clear (e p : Nat)
  | size (e : Nat) (width height : Int)
  | source (s : Nat) (v : Option Int)
  | theme (e : Nat) (t : Option Nat)
  | addStyle (host at_ : Nat) (d : Doc)
  | removeStyle (host at_ : Nat)
  /-- `apply_styling` for an element and all below it, as a layout does. -/
  | apply (e : Nat)
  deriving Repr

/-- A source has another value, which is told to the setters that listen. Where nothing has a value the setter's is taken
    even if its style is off by now (`on_binding_value_changed`). -/
def Machine.sourceChanged (before : Machine) (s : Nat) (m : Machine) (e : Nat) : Machine :=
  (before.store e).listening.foldl (fun m entry => m.withStore e (fun store =>
    match store.frames.find? (fun l => l.serial == entry.made && l.frame.setters.any (fun x => x.1 == entry.property && x.2 == .bound s)) with
    | none => store
    | some l => match store.find entry.property with
      | some v => if priorityOf l.frame.rank ≤ v.basePriority then lookAt m.default_ m.src entry.property false (some entry) store else store
      | none => take m.default_ m.src none l store (entry.property, .bound s))) m

def Machine.step (m : Machine) (event : Event) : Machine :=
  let all := m.elements.length
  let after : Machine := match event with
    | .enter e => (m.family e).foldl (fun m x => m.apply x) m
    | .insert p at_ e =>
      let m := (m.withElement p (fun x => { x with kids := x.kids.insertIdx at_ e })).withElement e ({ · with parent := some p })
      (m.family e).foldl (fun m x => m.apply x (some e)) m
    | .leave e => match (m.world.get e).parent with
      | some p =>
        let m := (m.withElement p (fun x => { x with kids := x.kids.filter (· != e) })).withElement e ({ · with parent := none })
        (m.family e).foldl (·.forget · 0) m
      | none => m
    | .addClass e c => m.withElement e (fun x => if x.classes.contains c then x else { x with classes := x.classes ++ [c] })
    | .removeClass e c => m.withElement e (fun x => { x with classes := x.classes.filter (· != c) })
    | .set e p v => m.withStore e (setLocal m.default_ p v)
    | .current e p v => m.withStore e (setCurrent m.default_ p v)
    | .clear e p => m.withStore e (clear m.default_ m.src p)
    | .size e w h => m.withElement e (fun x => { x with box := x.box.map ({ · with width := w, height := h }) })
    | .source s v => if m.src s == v then m else (List.range all).foldl (m.sourceChanged s) { m with sources := m.sources.set s v }
    | .theme e t =>
      let m := { m with themeOf := m.themeOf.set e t }
      ((List.range all).filter (fun x => (m.world.get x).templated == some e)).foldl (·.forget · 1) (m.forget e 2)
    | .addStyle h at_ d =>
      let m := { m with stylesOf := m.stylesOf.modify h (·.insertIdx at_ d) }
      if d.hasSetters then (m.family h).foldl (·.forget · 0) m else m
    | .removeStyle h at_ =>
      let ids := (((m.stylesOf.getD h [])[at_]?).map Doc.ids).getD []
      let m := { m with stylesOf := m.stylesOf.modify h (·.eraseIdx at_) }
      (m.family h).foldl (fun m e => m.takeOff e (fun f => ids.contains f.style)) m
    | .apply e => (m.family e).foldl (fun m x => m.apply x) m
  after.settle (2 * all + 2)

/-- Runs events, and gives what is told at each element with each of them. -/
def Machine.run (m : Machine) (events : List Event) : Machine := events.foldl Machine.step m

/-- A button (class 1, derived from 0) in a panel: a theme, a style of the panel, a class and a local value. -/
theorem an_example_of_each_priority :
    let theme : Theme := { id := 1, target := 0, setters := [(0, .plain 10), (1, .plain 11)] }
    let rule : Doc := .style 2 (some (.node (.child (.node .any (some (2, true)) none [])) (some (0, false)) none [7])) [(0, .plain 20)] .done .done
    let m : Machine := { base := [none, some 0, none], elements := [{ key := 2, kids := [1] }, { key := 1, parent := some 0 }]
                         themes := [theme], themeOf := [none, some 1], stylesOf := [[rule], []], defaults := [0, 0], stores := [{}, {}]
                         applied := [[], []] }
    let shown := m.run [.enter 0]
    let classed := shown.run [.addClass 1 7]
    let locally := classed.run [.set 1 0 30]
    let cleared := locally.run [.clear 1 0, .removeClass 1 7]
    ([shown, classed, locally, cleared].map (fun m => (m.value 1 0, (m.store 1).priorityOf 0, m.value 1 1))) =
      [(10, 3, 11), (20, 1, 11), (30, 0, 11), (10, 3, 11)] := by decide

end FerroLean.Src.FerroUIBase.StyleMachine
