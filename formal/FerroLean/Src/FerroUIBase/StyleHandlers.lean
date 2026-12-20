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
  deriving DecidableEq, Repr

def Rule.priority (r : Rule) : Nat := if r.asks.isEmpty then 3 else 1

/-- A style at the element. `told` is the last value its activator told, none before anybody asked it. -/
structure Frame where
  rule : Rule
  seen : Bool := false
  told : Option Bool := none
  deriving Repr

structure Object where
  property : Nat
  value : Int
  priority : Nat := 99
  current : Bool := false
  /-- The place of the frame that gave the value. -/
  giver : Option Nat := none
  deriving DecidableEq, Repr

inductive Event where
  | enter
  | addClass (c : Nat)
  | removeClass (c : Nat)
  | set (p : Nat) (v : Int)
  | current (p : Nat) (v : Int)
  | clear (p : Nat)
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
  objects : List Object := []
  /-- The objects that are in the store, by property. -/
  values : List (Nat × Nat) := []
  /-- The frames whose activators listen to the classes, in the order they began. -/
  listeners : List Nat := []
  handlers : List Handler := []
  changes : List (Nat × Int) := []
  /-- As upstream: a frame that was on when it was asked gives all of its setters. -/
  asUpstream : Bool := false
  /-- A setter was not offered, because a handler had turned its frame off. Upstream offers it. -/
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
    let on := f.rule.asks.isEmpty || classesMatch s.classes f.rule.asks
    let s := if f.told.isNone && !f.rule.asks.isEmpty then { s with listeners := s.listeners ++ [i] } else s
    ({ s with frames := s.frames.modify i (fun f => { f with seen := on, told := some (f.told.getD on) }) }, on, on != f.seen)

/-- Whether a frame that was asked may still give: a handler may have turned it off. -/
def stillOn (s : State) (f : Frame) : Bool := s.asUpstream || f.rule.asks.isEmpty || classesMatch s.classes f.rule.asks

def stronger (s : State) (n : Option Nat) (i priority : Nat) : Bool := match n with
  | none => true
  | some n => let o := object s n; priority < o.priority || (priority == o.priority && o.current && o.giver != some i)

def begin_ (clearsLocal : Bool) (o : Object) : Object :=
  if clearsLocal ∨ (o.priority ≠ 0 ∧ o.current = false) then { o with priority := 99 } else o

/-- The end of a look for one object, which takes whatever the store has for the property with it. -/
def finish (s : State) (n : Nat) : State :=
  let o := object s n
  if o.priority = 99 ∧ o.current = false then
    let s := { s with values := s.values.filter (·.1 ≠ o.property) }
    let s := if o.value = default_ o.property then s else tell s o.property (default_ o.property)
    change s n (fun o => { o with value := default_ o.property, giver := none })
  else s

/-- A property gets a value from the frame `i`, in the object it has or in a new one. -/
def give (s : State) (p i k : Nat) (v : Int) : State := match objectOf s p with
  | some n => write tell s n v k false (some i)
  | none => write tell (make s p).1 (make s p).2 v k false (some i)

/-- A setter of the frame `i`. -/
def offer (i : Nat) (f : Frame) (s : State) (setter : Nat × Int) : State :=
  if stillOn s f then
    if stronger s (objectOf s setter.1) i f.rule.priority then give tell s setter.1 i f.rule.priority setter.2 else s
  else { s with held := true }

/-- All that the frame `i` gives. A handler may turn it off while its setters are offered: it gives nothing from then on. -/
def ask (s : State) (i : Nat) : State :=
  if (look s i).2.1 then match (look s i).1.frames[i]? with
    | none => (look s i).1
    | some f => f.rule.setters.foldl (offer tell i f) (look s i).1
  else (look s i).1

def beginAll (s : State) : State := s.values.foldl (fun s v => change s v.2 (begin_ false)) s
def askAll (s : State) : State := (List.range s.frames.length).reverse.foldl (ask tell) s
def endAll (s : State) : State := (s.values.reverse.map (·.2)).foldl (finish tell) s
/-- `reevaluate_effective_values`. -/
def lookAll (s : State) : State := endAll tell (askAll tell (beginAll s))

/-- `reevaluate_effective_value` from the frame `i` down, for the object the look began with. -/
def lookDown (p : Nat) : List Nat → Option Nat → State → State
  | [], n, s => (n.map (finish tell s)).getD s
  | i :: rest, n, s => match s.frames[i]? with
    | none => s
    | some f =>
      if (n.map (fun n => decide ((object s n).priority < f.rule.priority))).getD false then (n.map (finish tell s)).getD s else
        match f.rule.setters.lookup p with
        | none => lookDown p rest n s
        | some v =>
          let (s, on, turned) := look s i
          if turned && f.rule.setters.length > 1 then lookAll tell s
          else if on && stronger s n i f.rule.priority then
            let (s, m) := match n with | some m => (s, m) | none => make s p
            lookDown p rest (some m) (write tell s m v f.rule.priority false (some i))
          else lookDown p rest n s

def lookAt (s : State) (p : Nat) (clearsLocal : Bool) : State :=
  let n := objectOf s p
  let s := (n.map (fun n => change s n (begin_ clearsLocal))).getD s
  lookDown tell p (List.range s.frames.length).reverse n s

/-- The activator of the frame `i` hears of the classes, and looks whether its answer is another one. -/
def hear (s : State) (i : Nat) : State := match s.frames[i]? with
  | none => s
  | some f =>
    let on := classesMatch s.classes f.rule.asks
    if f.told = some on then s else
      let s := { s with frames := s.frames.modify i (fun f => { f with told := some on }) }
      match f.rule.setters with
      | [] => s
      | [(p, _)] => lookAt tell s p false
      | _ => lookAll tell s
/-- The activators that listened before the classes changed hear of it one after the other. -/
def classesChanged (s : State) : State := s.listeners.foldl (hear tell) s

/-- A value that is not from a style, in the object the property has or in a new one. -/
def put (s : State) (p : Nat) (v : Int) (current : Bool) : State :=
  let (s, n) := match objectOf s p with | some n => (s, n) | none => make s p
  write tell s n v (if current then (object s n).priority else 0) current (object s n).giver

def happen (s : State) : Event → State
  | .enter => lookAll tell s
  | .addClass c => if s.classes.contains c then s else classesChanged tell { s with classes := s.classes ++ [c] }
  | .removeClass c => if s.classes.contains c then classesChanged tell { s with classes := s.classes.filter (· ≠ c) } else s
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
  if f.rule.asks.isEmpty || classesMatch s.classes f.rule.asks then f.rule.setters.lookup p else none)).getD (default_ p)

def start (rules : List Rule) (handlers : List Handler) (asUpstream : Bool := false) : State :=
  { asUpstream, frames := (rules.filter (·.asks.isEmpty) ++ rules.filter (!·.asks.isEmpty)).map ({ rule := · }), handlers }

/-- A handler of the first value takes the class away again. The second one is not given any more. Upstream gives it all the
    same, and it stays while the style is off. -/
theorem a_style_that_a_handler_turned_off_gives_nothing_more :
    let run := fun up => act 1 (act 1 (start [⟨[0], [(0, 5), (1, 6)]⟩] [⟨0, 5, .removeClass 0⟩] up) .enter) (.addClass 0)
    ((run false).value 1, (run true).value 1, (run true).styled 1) = ((101, 99, false), (6, 1, false), 101) := by decide

end FerroLean.Src.FerroUIBase.StyleHandlers
