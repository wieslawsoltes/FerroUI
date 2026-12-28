import FerroLean.Src.FerroUIBase.StyleDocuments

/-!
  # FerroLean.Src.FerroUIBase.StyleStore

  The values of one element with their history (`property_store/value_store.rs`, `effective_value.rs`): what
  `set_current_value` leaves depends on what was there, and on when the frames were looked at since. So this part of the
  specification is a machine, which says the changes in the order they are told, too.

  `lookAll` and `lookAt` are `reevaluate_effective_values` and `reevaluate_effective_value`. Priorities: animation -1, local value 0, trigger 1, template 2, style 3,
  and 99 for none.
-/

namespace FerroLean.Src.FerroUIBase.StyleStore
open FerroLean.Src.FerroUIBase.StyleDocuments

/-- A frame at an element, with a number of its own for what is made for it. -/
structure Live where
  frame : Frame
  serial : Nat
  /-- Whether it was on when it was asked last (`StyleInstance::is_active`). -/
  seen : Bool := false
  /-- The parents of all elements when it was attached: an activator goes on listening to who was around then. -/
  parents : List (Option Nat) := []
  /-- The same for what is shown, where a query looks for its container. -/
  shown : List (Option Nat) := []
  deriving Repr

/-- What gives a value: the setter of a style, or for a binding or a template what was made of it for this frame. -/
structure Entry where
  style : Nat
  property : Nat
  made : Nat
  deriving DecidableEq, Repr

def entryOf (l : Live) (p : Nat) (v : Value) : Entry := ⟨l.frame.style, p, match v with | .plain _ => 0 | _ => l.serial⟩

def none_ : Int := 99
def priorityOf (rank : Nat) : Int := if rank / 3 = 0 then -1 else (rank / 3 : Nat)

/-- The value of a property that has one of its own. -/
structure Effective where
  property : Nat
  value : Int
  base : Int
  priority : Int
  basePriority : Int
  /-- `is_overriden_current_value`. -/
  current : Bool
  entry : Option Entry
  deriving DecidableEq, Repr

/-- A change that is told: a value that became another one. -/
structure Change where
  property : Nat
  value : Int
  deriving DecidableEq, Repr

structure Store where
  /-- By property. -/
  values : List Effective := []
  /-- From the weakest to the strongest. -/
  frames : List Live := []
  told : List Change := []
  /-- The setters that were asked for their value and listen to its source since, in the order they began. -/
  listening : List Entry := []
  deriving Repr

def Store.find (s : Store) (p : Nat) : Option Effective := s.values.find? (·.property == p)
def Store.tell (s : Store) (p : Nat) (before after : Int) : Store :=
  if before == after then s else { s with told := s.told ++ [⟨p, after⟩] }

def insert (v : Effective) : List Effective → List Effective
  | [] => [v]
  | x :: rest => if x.property < v.property then x :: insert v rest
    else if x.property == v.property then v :: rest else v :: x :: rest
def Store.keep (s : Store) (v : Effective) : Store := { s with values := insert v s.values }
def Store.drop (s : Store) (p : Nat) : Store := { s with values := s.values.filter (·.property != p) }

/-- `set_and_raise_core`: the value at a priority, the base value with it when it is no animation. -/
def put (v : Effective) (priority value : Int) (current : Bool) : Effective :=
  let v := { v with current }
  if priority ≤ v.priority then
    if 0 ≤ priority ∧ priority ≤ v.basePriority then { v with value, base := value, priority, basePriority := priority }
    else { v with value, priority }
  else if 0 ≤ priority ∧ priority ≤ v.basePriority then { v with base := value, basePriority := priority }
  else v

def fresh (defaults : Nat → Int) (p : Nat) : Effective := ⟨p, defaults p, defaults p, none_, none_, false, none⟩

/-- `has_higher_priority`: a current value gives way to anything stronger, and to another setter of its own priority. -/
def comesBefore (entry : Entry) (priority : Int) (changed : Option Entry) : Option Effective → Bool
  | none => true
  | some v => (priority < v.priority && priority < v.basePriority)
      || (priority == v.priority && v.current && (v.entry != some entry || changed == some entry))
      || (-1 < priority && priority < v.basePriority)

variable (defaults : Nat → Int) (src : Sources)

/-- One setter of a frame that is on. -/
def offer (changed : Option Entry) (l : Live) (s : Store) (setter : Nat × Value) : Store :=
  let (p, given_) := setter
  let entry := entryOf l p given_
  let priority := priorityOf l.frame.rank
  match given src given_ with
  | none => s
  | some value =>
    if comesBefore entry priority changed (s.find p) then
      let before := (s.find p).getD (fresh defaults p)
      let after := { put before priority value false with entry := some entry }
      (s.keep after).tell p before.value after.value
    else s

/-- Who listens after an offer: the setter that was asked, also when its source had no value, and no more the one whose
    value it replaced. -/
def hear (changed : Option Entry) (l : Live) (s : Store) (setter : Nat × Value) : List Entry :=
  let entry := entryOf l setter.1 setter.2
  if comesBefore entry (priorityOf l.frame.rank) changed (s.find setter.1) then
    let all := if s.listening.contains entry then s.listening else s.listening ++ [entry]
    match given src setter.2, (s.find setter.1).bind (·.entry) with
    | some _, some old => if old == entry then all else all.filter (· != old)
    | _, _ => all
  else s.listening
def take (changed : Option Entry) (l : Live) (s : Store) (setter : Nat × Value) : Store :=
  { offer defaults src changed l s setter with listening := hear src changed l s setter }
/-- The setters whose values ended do not listen any more. -/
def quiet (before after : Store) (l : List Entry) : List Entry :=
  l.filter (fun e => !(before.values.any (fun v => v.entry == some e && (after.find v.property).isNone)))

/-- `begin_reevaluation`: what came from frames has to be given again; a local and a current value stay. -/
def begin_ (clearsLocal : Bool) (v : Effective) : Effective :=
  { v with priority := if clearsLocal ∨ (v.priority ≠ 0 ∧ v.current = false) then none_ else v.priority
           basePriority := if clearsLocal ∨ (v.basePriority ≠ 0 ∧ v.current = false) then none_ else v.basePriority }

def finish (s : Store) (p : Nat) : Store := match s.find p with
  | none => s
  | some v => if v.priority == none_ && !v.current then
      if v.basePriority == none_ then (s.drop p).tell p v.value (defaults p)
      else let after := put v v.basePriority v.base false
        (s.keep after).tell p v.value after.value
    else s

/-- The setters of a frame that is on are offered one after the other. -/
def offerAll (changed : Option Entry) (s : Store) (l : Live) : Store :=
  if l.frame.on then l.frame.setters.foldl (offer defaults src changed l) s else s

/-- `reevaluate_effective_values`. The strongest frame is asked first; what has no value any more is told last, from the
    last property to the first. -/
def lookAtValues (changed : Option Entry) (s : Store) : Store × Store :=
  let begun : Store := { s with values := s.values.map (begin_ false), frames := s.frames.map (fun (l : Live) => { l with seen := l.frame.on }) }
  let asked := begun.frames.reverse.foldl (offerAll defaults src changed) begun
  (asked, (asked.values.map (·.property)).reverse.foldl (finish defaults) asked)
def lookAll (changed : Option Entry) (s : Store) : Store :=
  let (asked, finished) := lookAtValues defaults src changed s
  let ears := s.frames.reverse.foldl (fun s l => if l.frame.on then l.frame.setters.foldl (take defaults src changed l) s else s)
    { s with values := s.values.map (begin_ false) }
  { finished with listening := quiet asked finished ears.listening }

def Store.see (s : Store) (l : Live) : Store :=
  { s with frames := s.frames.map (fun (x : Live) => if x.serial == l.serial then { x with seen := x.frame.on } else x) }

/-- A frame that is weaker than what the property has: a look at one property stops there. -/
def isWeaker (p : Nat) (l : Live) (s : Store) : Bool := match s.find p with
  | some v => decide (v.priority < priorityOf l.frame.rank ∧ v.basePriority < priorityOf l.frame.rank)
  | none => false

/-- The frames one value is looked for in, the strongest first: one that was turned since it was asked last and has more than
    this value has all of them looked at (`none`). -/
def askOne (p : Nat) (changed : Option Entry) : List Live → Store → Option Store × Store
  | [], s => (some s, s)
  | l :: rest, s =>
    if isWeaker p l s then (some s, s) else
      match l.frame.setters.find? (·.1 == p) with
      | none => askOne p changed rest s
      | some setter =>
        let turned := l.frame.on != l.seen
        let s := if turned then s.see l else s
        if turned && l.frame.setters.length > 1 then (none, s)
        else askOne p changed rest (if l.frame.on then take defaults src changed l s setter else s)

/-- `reevaluate_effective_value`. -/
def lookAt (p : Nat) (clearsLocal : Bool) (changed : Option Entry) (s : Store) : Store :=
  let begun : Store := { s with values := s.values.map (fun (v : Effective) => if v.property == p then begin_ clearsLocal v else v) }
  match askOne defaults src p changed begun.frames.reverse begun with
  | (some asked, _) => let finished := finish defaults asked p; { finished with listening := quiet asked finished asked.listening }
  | (none, so_far) => lookAll defaults src changed so_far

def setLocal (p : Nat) (value : Int) (s : Store) : Store :=
  let before := (s.find p).getD (fresh defaults p)
  let after := put before 0 value false
  (s.keep after).tell p before.value after.value

/-- `set_current_value`: the value changes and its priority does not. -/
def setCurrent (p : Nat) (value : Int) (s : Store) : Store :=
  let before := (s.find p).getD (fresh defaults p)
  let after := put before before.priority value true
  (s.keep after).tell p before.value after.value

def clear (p : Nat) (s : Store) : Store := match s.find p with
  | some v => if v.priority == 0 || v.current then
      lookAt defaults src p true none (s.keep { v with current := false })
    else s
  | none => s

/-- `insert_frame`. -/
def addLive (l : Live) : List Live → List Live
  | [] => [l]
  | x :: rest => if l.frame.rank ≤ x.frame.rank then x :: addLive l rest else l :: x :: rest

/-- `on_frame_activation_changed`: a frame with one setter has its property looked at, one with more has all of them. -/
def turned (f : Frame) (s : Store) : Store := match f.setters with
  | [] => s
  | [(p, _)] => lookAt defaults src p false none s
  | _ => lookAll defaults src none s

def Store.valueOf (s : Store) (p : Nat) : Int := ((s.find p).map (·.value)).getD (defaults p)
def Store.priorityOf (s : Store) (p : Nat) : Int := ((s.find p).map (·.priority)).getD none_
def Store.isCurrent (s : Store) (p : Nat) : Bool := ((s.find p).map (·.current)).getD false

/-- A current value stays while its own frame is turned off and on, and goes when a weaker frame of its priority is looked at. -/
theorem current_values_have_a_history :
    let defaults := fun _ => 0
    let strong : Live := ⟨⟨1, 9, 0, true, [(0, .plain 5)]⟩, 1, true, [], []⟩
    let weak : Live := ⟨⟨2, 9, 0, true, [(0, .plain 4)]⟩, 2, true, [], []⟩
    let start (frames : List Live) : Store := setCurrent defaults 0 7 (lookAll defaults (fun _ => none) none { frames })
    ((lookAll defaults (fun _ => none) none (start [strong])).valueOf defaults 0,
      (lookAll defaults (fun _ => none) none (start [weak, strong])).valueOf defaults 0,
      (lookAt defaults (fun _ => none) 0 true none (start [strong])).isCurrent 0) = (7, 4, false) := by decide

end FerroLean.Src.FerroUIBase.StyleStore
