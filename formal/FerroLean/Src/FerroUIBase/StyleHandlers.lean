import FerroLean.Src.FerroUIBase.StyleSelectors

/-!
  # FerroLean.Src.FerroUIBase.StyleHandlers

  Handlers that change an element while a change of it is told. One element, styles that ask for classes, plain values:
  the loops of `value_store.rs` step by step, which go on after the handler with what is there then. An effective value
  is an object with a number, because a loop that began before the handler may hold one that is in the store no more.
-/

namespace FerroLean.Src.FerroUIBase.StyleHandlers
open FerroLean.Src.FerroUIBase.StyleSelectors

structure Rule where
  /-- The classes it asks for; without any it is always on. -/
  asks : List Nat
  setters : List (Nat × Int)
  /-- It asks for classes of the parent of the element. -/
  ofParent : Bool := false
  deriving DecidableEq, Repr

def Rule.priority (r : Rule) : Nat := if r.asks.isEmpty then 3 else 1

/-- A style at the element. `told` is the last value its activator told, none before anybody asked it. -/
structure Frame where
  rule : Rule
  /-- Which style it is of. A style that is applied again gives its values from the same setters. -/
  key : Nat := 0
  seen : Bool := false
  told : Option Bool := none
  /-- Its style was removed. -/
  gone : Bool := false
  deriving Repr

structure Object where
  property : Nat
  value : Int
  priority : Nat := 99
  current : Bool := false
  /-- The style that gave the value. -/
  giver : Option Nat := none
  deriving DecidableEq, Repr

inductive Event where
  | enter
  | addClass (c : Nat)
  | removeClass (c : Nat)
  | set (p : Nat) (v : Int)
  | current (p : Nat) (v : Int)
  | clear (p : Nat)
  | addParentClass (c : Nat)
  | removeParentClass (c : Nat)
  /-- The style at this place among the frames is removed from its list. -/
  | removeRule (i : Nat)
  /-- A style comes first in the list. All styles are taken from the element until they are applied again. -/
  | addRule (r : Rule)
  | apply
  deriving DecidableEq, Repr

/-- When the property is told to have the value, the event happens, once. -/
structure Handler where
  property : Nat
  value : Int
  event : Event
  deriving DecidableEq, Repr

structure State where
  /-- From the weakest to the strongest. -/
  frames : List Frame
  classes : List Nat := []
  parentClasses : List Nat := []
  /-- The styles of the list with their keys, and whether the element has them. -/
  rules : List (Nat × Rule) := []
  applied : Bool := true
  /-- Counts the changes of the frames (`frame_generation`): a look that sees it move begins again. -/
  generation : Nat := 0
  objects : List Object := []
  /-- The objects that are in the store, by property. -/
  values : List (Nat × Nat) := []
  /-- The frames whose activators listen to the classes, in the order they began. -/
  listeners : List Nat := []
  handlers : List Handler := []
  changes : List (Nat × Int) := []
  /-- As upstream: a frame that was on when it was asked gives all of its setters. -/
  asUpstream : Bool := false
  /-- FerroUI did something else than upstream: a setter was not offered, because a handler had turned its frame off, a
      look was made for an answer that was never told, or a value that a handler began was left. -/
  held : Bool := false
  deriving Repr

def default_ (p : Nat) : Int := 100 + p


def objectOf (s : State) (p : Nat) : Option Nat := s.values.lookup p
def object (s : State) (n : Nat) : Object := s.objects.getD n ⟨0, 0, 99, false, none⟩
def change (s : State) (n : Nat) (f : Object → Object) : State := { s with objects := s.objects.modify n f }
def keep (p n : Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => [(p, n)]
  | x :: rest => if x.1 < p then x :: keep p n rest else if x.1 = p then (p, n) :: rest else (p, n) :: x :: rest
def make (s : State) (p : Nat) : State × Nat :=
  ({ s with objects := s.objects ++ [⟨p, default_ p, 99, false, none⟩], values := keep p s.objects.length s.values }, s.objects.length)

/-- Whether the style is on now. -/
def isOn (s : State) (f : Frame) : Bool :=
  !f.gone && (f.rule.asks.isEmpty || classesMatch (if f.rule.ofParent then s.parentClasses else s.classes) f.rule.asks)

abbrev Tell := State → Nat → Int → State
variable (tell : Tell)

/-- `set_and_raise`: the object has the value before anybody hears of it. -/
def write (s : State) (n : Nat) (value : Int) (priority : Nat) (current : Bool) (giver : Option Nat) : State :=
  let o := object s n
  let s := change s n (fun o => { o with value, priority, current, giver })
  if o.value = value then s else tell s o.property value

/-- `get_is_active`: the first who asks has the activator listen. -/
def look (s : State) (i : Nat) : State × Bool × Bool := match s.frames[i]? with
  | none => (s, false, false)
  | some f =>
    let on := isOn s f
    let s := if f.told.isNone && !f.rule.asks.isEmpty && !f.gone then { s with listeners := s.listeners ++ [i] } else s
    ({ s with frames := s.frames.modify i (fun f => { f with seen := on, told := some (f.told.getD on) }) }, on, on != f.seen)

/-- Whether a frame that was asked may still give: a handler may have turned it off. -/
def stillOn (s : State) (f : Frame) : Bool := s.asUpstream || isOn s f

def stronger (s : State) (n : Option Nat) (i priority : Nat) : Bool := match n with
  | none => true
  | some n => let o := object s n; priority < o.priority || (priority == o.priority && o.current && o.giver != some i)

def begin_ (clearsLocal : Bool) (o : Object) : Object :=
  if clearsLocal ∨ (o.priority ≠ 0 ∧ o.current = false) then { o with priority := 99 } else o

/-- The end of a look for one object. A handler may have ended it by now and begun another one for the property: that one
    stays. Upstream takes it away without telling anybody. -/
def finish (s : State) (n : Nat) : State :=
  let o := object s n
  if o.priority = 99 ∧ o.current = false then
    if s.asUpstream = false ∧ (objectOf s o.property).any (· != n) then { s with held := true } else
      let s := { s with values := s.values.filter (·.1 ≠ o.property) }
      let s := if o.value = default_ o.property then s else tell s o.property (default_ o.property)
      change s n (fun o => { o with value := default_ o.property, giver := none })
  else s

/-- A property gets a value from the frame `i`, in the object it has or in a new one. -/
def give (s : State) (p i k : Nat) (v : Int) : State := match objectOf s p with
  | some n => write tell s n v k false (some i)
  | none => write tell (make s p).1 (make s p).2 v k false (some i)

/-- A setter of a frame, in a look that began in the generation `g`. -/
def offer (g : Nat) (f : Frame) (s : State) (setter : Nat × Int) : State :=
  if s.generation ≠ g then s else if stillOn s f then
    if stronger s (objectOf s setter.1) f.key f.rule.priority then give tell s setter.1 f.key f.rule.priority setter.2 else s
  else { s with held := true }

/-- All that the frame `i` gives. A handler may turn it off while its setters are offered: it gives nothing from then on. -/
def ask (g : Nat) (s : State) (i : Nat) : State :=
  if s.generation ≠ g then s else
    if (look s i).2.1 then match (look s i).1.frames[i]? with
      | none => (look s i).1
      | some f => f.rule.setters.foldl (offer tell g f) (look s i).1
    else (look s i).1

def beginAll (s : State) : State := s.values.foldl (fun s v => change s v.2 (begin_ false)) s
def askAll (g : Nat) (s : State) : State := (List.range s.frames.length).reverse.foldl (ask tell g) s
def endAll (s : State) : State := (s.values.reverse.map (·.2)).foldl (finish tell) s
/-- `reevaluate_effective_values`: it begins again when a handler removed a style, at most as often as there are styles. -/
def lookAllAgain : Nat → State → State
  | 0, s => endAll tell (askAll tell s.generation (beginAll s))
  | more + 1, s =>
    let after := askAll tell s.generation (beginAll s)
    if after.generation = s.generation then endAll tell after else lookAllAgain more after
def lookAll (s : State) : State := lookAllAgain tell s.frames.length s

/-- `reevaluate_effective_value` from the frame `i` down, for the object the look began with. `again` begins anew. -/
def lookDown (again : Option Nat → State → State) (g p : Nat) : List Nat → Option Nat → State → State
  | [], n, s => (n.map (finish tell s)).getD s
  | i :: rest, n, s => match s.frames[i]? with
    | none => s
    | some f =>
      if (n.map (fun n => decide ((object s n).priority < f.rule.priority))).getD false then (n.map (finish tell s)).getD s else
        match f.rule.setters.lookup p with
        | none => lookDown again g p rest n s
        | some v =>
          let (s, on, turned) := look s i
          if turned && f.rule.setters.length > 1 then lookAll tell s
          else if on && stronger s n f.key f.rule.priority then
            let (s, m) := match n with | some m => (s, m) | none => make s p
            let s := write tell s m v f.rule.priority false (some f.key)
            if s.generation = g then lookDown again g p rest (some m) s else again (some m) s
          else lookDown again g p rest n s

def lookAtAgain (p : Nat) (clearsLocal : Bool) : Nat → Option Nat → State → State
  | 0, _, s => s
  | more + 1, n, s =>
    let s := (n.map (fun n => change s n (begin_ clearsLocal))).getD s
    lookDown tell (lookAtAgain p clearsLocal more) s.generation p (List.range s.frames.length).reverse n s
def lookAt (s : State) (p : Nat) (clearsLocal : Bool) : State := lookAtAgain tell p clearsLocal (s.frames.length + 1) (objectOf s p) s

/-- `on_frame_activation_changed`: a frame with one setter has its property looked at, one with more has all of them. -/
def lookFor (f : Frame) (s : State) : State := match f.rule.setters with
  | [] => s
  | [(p, _)] => lookAt tell s p false
  | _ => lookAll tell s

/-- The activator of the frame `i` hears of the classes, and looks whether its answer is another one than it told last, or
    than the last look saw: a look may have seen an answer that was never told, and that is another one again by now.
    Upstream asks only for what it told, so what the look saw stays. -/
def hear (s : State) (i : Nat) : State := match s.frames[i]? with
  | none => s
  | some f =>
    if f.gone ∨ (f.told = some (isOn s f) ∧ (s.asUpstream = true ∨ f.seen = isOn s f)) then s else
      lookFor tell f { s with frames := s.frames.modify i (fun x => { x with told := some (isOn s f) }), held := s.held || f.told == some (isOn s f) }
/-- The activators that listened before the classes of the element or of its parent changed hear of it one after the other. -/
def classesChanged (ofParent : Bool) (s : State) : State :=
  (s.listeners.filter (fun i => (s.frames[i]?.map (·.rule.ofParent)) == some ofParent)).foldl (hear tell) s

/-- A value that is not from a style, in the object the property has or in a new one. -/
def put (s : State) (p : Nat) (v : Int) (current : Bool) : State :=
  let (s, n) := match objectOf s p with | some n => (s, n) | none => make s p
  write tell s n v (if current then (object s n).priority else 0) current (object s n).giver

/-- The frames of styles, from the weakest to the strongest. -/
def framesOf (rules : List (Nat × Rule)) : List Frame :=
  (rules.filter (·.2.asks.isEmpty) ++ rules.filter (!·.2.asks.isEmpty)).map (fun (key, rule) => { rule, key })

def happen (s : State) : Event → State
  | .enter => lookAll tell s
  | .addClass c => if s.classes.contains c then s else classesChanged tell false { s with classes := s.classes ++ [c] }
  | .removeClass c => if s.classes.contains c then classesChanged tell false { s with classes := s.classes.filter (· ≠ c) } else s
  | .addParentClass c => if s.parentClasses.contains c then s else classesChanged tell true { s with parentClasses := s.parentClasses ++ [c] }
  | .removeParentClass c => if s.parentClasses.contains c then classesChanged tell true { s with parentClasses := s.parentClasses.filter (· ≠ c) } else s
  | .removeRule i => if (s.frames[i]?.map (!·.gone)).getD false then lookAll tell { s with
      frames := s.frames.modify i (fun f => { f with gone := true }), generation := s.generation + 1, listeners := s.listeners.filter (· ≠ i)
      rules := s.rules.filter (fun x => some x.1 ≠ s.frames[i]?.map (·.key)) } else s
  | .addRule r =>
    let s := { s with rules := (s.rules.length + 100, r) :: s.rules, applied := false }
    if s.frames.all (·.gone) then s else
      lookAll tell { s with frames := s.frames.map (fun f => { f with gone := true }), generation := s.generation + 1, listeners := [] }
  | .apply => if s.applied then s else
    lookAll tell { s with frames := framesOf s.rules, generation := s.generation + 1, applied := true }
  | .set p v => put tell s p v false
  | .current p v => put tell s p v true
  | .clear p => match objectOf s p with
    | some n => if (object s n).priority = 0 ∨ (object s n).current then lookAt tell (change s n (fun o => { o with current := false })) p true else s
    | none => s


/-- What happens, with the handlers in it. Each handler runs once, so as much fuel as there are handlers is enough. -/
def act : Nat → State → Event → State
  | 0, s, e => happen (fun s p v => { s with changes := s.changes ++ [(p, v)] }) s e
  | fuel + 1, s, e => happen (fun s p v =>
      let s := { s with changes := s.changes ++ [(p, v)] }
      match s.handlers.find? (fun h => h.property = p ∧ h.value = v) with
      | some h => act fuel { s with handlers := s.handlers.erase h } h.event
      | none => s) s e

def State.value (s : State) (p : Nat) : Int × Nat × Bool := match objectOf s p with
  | some n => let o := object s n; (o.value, o.priority, o.current)
  | none => (default_ p, 99, false)

/-- What is there when nobody interferes: the frames that are on now, the strongest first. -/
def State.styled (s : State) (p : Nat) : Int := (s.frames.reverse.findSome? (fun f =>
  if isOn s f then f.rule.setters.lookup p else none)).getD (default_ p)

def start (rules : List Rule) (handlers : List Handler) (asUpstream : Bool := false) : State :=
  let rules := rules.zipIdx.map (fun (r, i) => (i, r))
  { asUpstream, rules, frames := framesOf rules, handlers }

/-- A handler of the first value takes the class away again. The second one is not given any more. Upstream gives it all the
    same, and it stays while the style is off. -/
theorem a_style_that_a_handler_turned_off_gives_nothing_more :
    let run := fun up => act 1 (act 1 (start [⟨[0], [(0, 5), (1, 6)], false⟩] [⟨0, 5, .removeClass 0⟩] up) .enter) (.addClass 0)
    ((run false).value 1, (run true).value 1, (run true).styled 1) = ((101, 99, false), (6, 1, false), 101) := by decide

/-- A class turns two styles on. The look for the stronger one gives the value of the weaker one too, before its activator told
    anything, and a handler of that value takes away a class the weaker one needs. Its activator has nothing to tell. -/
theorem what_was_seen_and_never_told_goes_too :
    let run := fun up => [.enter, .addClass 2, .addClass 0].foldl (act 1)
      (start [⟨[0, 2], [(0, 2), (1, 2)], false⟩, ⟨[0], [(2, 3), (1, 0)], false⟩] [⟨0, 2, .removeClass 2⟩] up)
    ((run false).value 0, (run true).value 0, (run true).styled 0) = ((100, 99, false), (2, 1, false), 100) := by decide

/-- A handler of a value turns its style off, and one of the default turns it on again: the look that began first ends the
    value it knows, and upstream takes the new one away with it, without telling anybody. -/
theorem a_value_that_a_handler_began_stays :
    let run := fun up => [.enter, .addClass 0].foldl (act 2) (start [⟨[0], [(0, 5)], false⟩] [⟨0, 5, .removeClass 0⟩, ⟨0, 100, .addClass 0⟩] up)
    ((run false).value 0, (run true).value 0, (run true).styled 0, (run true).changes) =
      ((5, 1, false), (100, 99, false), 5, [(0, 5), (0, 100), (0, 5)]) := by decide

end FerroLean.Src.FerroUIBase.StyleHandlers
