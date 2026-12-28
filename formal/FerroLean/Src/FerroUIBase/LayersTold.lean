/-!
  # FerroLean.Src.FerroUIBase.LayersTold

  Who is told a change of a property (`language_binding::settle`, `ValueStore::go`).

  Every class of an object has a change handler, which calls that of its base class somewhere in it. Most classes do
  nothing else with most properties, and state so. Only the handlers of the others are called, each with the next one of
  them as that of its base class.

  A style changes many properties at once. Those that nobody hears have effects only, which are given together before the
  next change that somebody hears, and at the end.
-/

namespace FerroLean.Src.FerroUIBase.LayersTold

/-- A change handler: what it does with the state, given what the handler of its base class does. -/
abbrev Handler (S : Type) := (S → S) → S → S

/-- A class: its handler, and whether it states that it reacts to the property. -/
structure Layer (S : Type) where
  handler : Handler S
  reacts : Bool

/-- What a class states is true: one that does not react only calls the handler of its base class. -/
def Honest {S : Type} (layer : Layer S) : Prop := layer.reacts = false → ∀ base, layer.handler base = base

/-- The handlers of the classes, the most derived first. -/
def tell {S : Type} (layers : List (Layer S)) : S → S := layers.foldr (fun layer base => layer.handler base) id

/-- The handlers that react do together what all of them do. -/
theorem those_that_react_are_enough {S : Type} (layers : List (Layer S)) (honest : ∀ layer ∈ layers, Honest layer) :
    tell (layers.filter (·.reacts)) = tell layers := by
  induction layers with
  | nil => rfl
  | cons layer rest ih =>
    have ih := ih fun other h => honest other (List.mem_cons_of_mem _ h)
    have here := honest layer (List.mem_cons_self ..)
    cases h : layer.reacts with
    | true =>
      have : (layer :: rest).filter (·.reacts) = layer :: rest.filter (·.reacts) := by simp [h]
      rw [this]
      show layer.handler (tell (rest.filter (·.reacts))) = layer.handler (tell rest)
      rw [ih]
    | false =>
      have : (layer :: rest).filter (·.reacts) = rest.filter (·.reacts) := by simp [h]
      rw [this, ih]
      show tell rest = layer.handler (tell rest)
      rw [here h]

/-- A change: one that nobody hears and that has an effect, or one that somebody does something with. -/
inductive Change (S E : Type) where
  | quiet (effect : E)
  | loud (told : S → S)

/-- Effects that are given together do what they do one after the other. -/
structure Together {S E : Type} (union : E → E → E) (none : E) (give : E → S → S) : Prop where
  nothing : ∀ s, give none s = s
  both : ∀ a b s, give (union a b) s = give b (give a s)

def oneByOne {S E : Type} (give : E → S → S) : List (Change S E) → S → S
  | [], s => s
  | .quiet effect :: rest, s => oneByOne give rest (give effect s)
  | .loud told :: rest, s => oneByOne give rest (told s)

/-- `waiting`: the effects of the quiet changes since the last one that was heard. -/
def waiting {S E : Type} (union : E → E → E) (none : E) (give : E → S → S) : E → List (Change S E) → S → S
  | w, [], s => give w s
  | w, .quiet effect :: rest, s => waiting union none give (union w effect) rest s
  | w, .loud told :: rest, s => waiting union none give none rest (told (give w s))

/-- Whoever hears a change finds the effects of all before it, and at the end they are all there. -/
theorem effects_wait_unseen {S E : Type} {union : E → E → E} {none : E} {give : E → S → S} (h : Together union none give)
    (changes : List (Change S E)) : ∀ w s, waiting union none give w changes s = oneByOne give changes (give w s) := by
  induction changes with
  | nil => intro w s; rfl
  | cons change rest ih =>
    intro w s
    cases change with
    | quiet effect => simp only [waiting, oneByOne, ih, h.both]
    | loud told => simp only [waiting, oneByOne, ih, h.nothing]

/-- The effects are bits, and an element keeps those it was given: the case of `apply_effects`. -/
theorem bits_are_given_together {n : Nat} : Together (S := BitVec n) (fun a b : BitVec n => a ||| b) 0 (fun e s => s ||| e) where
  nothing := by intro s; simp
  both := by intro a b s; simp [BitVec.or_assoc]

end FerroLean.Src.FerroUIBase.LayersTold
