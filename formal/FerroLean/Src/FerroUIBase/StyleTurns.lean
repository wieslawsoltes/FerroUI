/-!
  # FerroLean.Src.FerroUIBase.StyleTurns

  What the style engine does when rules turn, without a look at every property of the element.

  * Current values (`property_store/style_part.rs`, `looks_change_current_values`; `property_store/effective_value.rs`,
    `finish_reevaluation`): a look replaces a value set by `set_current_value` only through a giver of its property; one
    that nothing gives keeps what it is, also at the end of the look (where the original coerces the default over it, a
    deviation). So an element whose current values nothing gives goes from state to state by the shared edge.
  * Rules that ask for classes above the element (`styling/engine/above.rs`): one activator is the OR of the original's
    activators for the elements above, each the AND of its parts; the elements above tell their activators in the order
    they began to listen, also after empty places are taken out.
  * Values of resource setters (`property_store/resource_entry.rs`): an entry looks its resource up again exactly when
    the expression of the original would, and a change of the resources forgets where the resource was found.
  * Animations of rules (`property_store/style_part.rs`, `tell_animations`): a trigger is told only where the rule turned
    since it was told last, so every turn is told once.
  * Changes of one class (`controls/classes.rs`, `ClassChange`): an activator of classes, and one of classes above, whose
    names do not have the class keeps its answer; a part whose rules do not ask for the class of its templated parent
    and have none open keeps its state. Neither looks.
  * Looks of combined activators (`styling/activators/style_activator_base.rs`, `look`; `look_at_sources` of the and,
    or and not activators): the value is that of the inputs just looked at, which an evaluation would read again and
    find the same, and an evaluation right after records nothing more.
  * Values told without a look (`property_store/style_part.rs`, `tell_kept`, `tell_lost_value`): a look takes the first
    giver with a value, so the strongest rule that is on is told where it has one, and an end where nothing gives.
-/

namespace FerroLean.Src.FerroUIBase.StyleTurns

/-! ## Current values -/

/-- What a look sees of an effective value: whether it was set over a style, took over from one, or is coerced on demand,
whether the edge tells its property, and whether something else that gives it changes the value (`is_changed_by_a_look`). -/
structure Value where
  overridden : Bool
  took : Bool
  explicit : Bool
  told : Bool
  changed : Bool

/-- `changes_by_a_look`. -/
def changesByALook (v : Value) : Bool := v.overridden || v.took || v.explicit

/-- `looks_change_current_values`: the element goes by a look. -/
def looksChange (vs : List Value) : Bool :=
  vs.any (fun v => changesByALook v && (v.told || v.changed))

/-- Where the element goes by the edge, each value either does not change by a look, or is one that the edge does not tell
and that nothing else changes. -/
theorem by_the_edge_every_value_is_kept (vs : List Value) (h : looksChange vs = false) :
    ∀ v ∈ vs, changesByALook v = false ∨ (v.told = false ∧ v.changed = false) := by
  intro v hv
  have hv' := List.any_eq_false.mp h v hv
  cases changed : changesByALook v <;> simp_all

/-- An effective value in a look: its priority (smaller is stronger), whether it is a current value, its value and the
entry it has. -/
structure Held where
  priority : Nat
  overridden : Bool
  value : Nat
  entry : Nat

/-- A giver of the property that a look meets, strongest first. -/
structure Giver where
  priority : Nat
  entry : Nat
  value : Nat

/-- `has_higher_priority` for a value that the look did not set yet. -/
def replaces (h : Held) (g : Giver) : Bool :=
  decide (g.priority < h.priority) || (decide (g.priority = h.priority) && h.overridden && decide (g.entry ≠ h.entry))

/-- A look at one property: the first giver that replaces the value gives it. -/
def look (h : Held) : List Giver → Held
  | [] => h
  | g :: gs => if replaces h g then ⟨g.priority, false, g.value, g.entry⟩ else look h gs

/-- `is_changed_by_a_look`: whether something that gives the property changes the value. One that a look begins anew is
changed by another giver that is as strong or stronger, and where its own is gone; the others by one that replaces them. -/
def isChanged (anew : Bool) (h : Held) (givers : List Giver) : Bool :=
  if anew then
    givers.any (fun g => decide (g.entry ≠ h.entry) && decide (g.priority ≤ h.priority))
      || !(givers.any (fun g => decide (g.entry = h.entry)))
  else givers.any (replaces h)

/-- A look that begins a value anew takes the first giver. -/
def lookAnew (givers : List Giver) : Option Held :=
  givers.head?.map (fun g => ⟨g.priority, false, g.value, g.entry⟩)

/-- Where nothing replaces the value, a look keeps it. -/
theorem a_look_keeps_what_nothing_replaces (h : Held) (givers : List Giver) (same : isChanged false h givers = false) :
    look h givers = h := by
  induction givers with
  | nil => rfl
  | cons g rest ih => simp_all [isChanged, look]

/-- Where a value is begun anew and nothing changes it, a look, which meets the strongest giver first, finds its own. -/
theorem a_look_that_begins_anew_finds_the_same (h : Held) (givers : List Giver)
    (sorted : givers.Pairwise (fun a b => a.priority ≤ b.priority))
    (own : ∀ g ∈ givers, g.entry = h.entry → g.priority = h.priority ∧ g.value = h.value)
    (same : isChanged true h givers = false) :
    lookAnew givers = some ⟨h.priority, false, h.value, h.entry⟩ := by
  cases givers with
  | nil => simp [isChanged] at same
  | cons g rest =>
    by_cases e : g.entry = h.entry
    · have := own g (by simp) e
      simp [lookAnew, e, this.1, this.2]
    · simp only [isChanged, ite_true, Bool.or_eq_false_iff, Bool.not_eq_false', List.any_eq_false,
        List.any_eq_true, decide_eq_true_eq, Bool.and_eq_true, not_and] at same
      obtain ⟨others, o, ho, is_own⟩ := same
      have later : o ∈ rest := (List.mem_cons.mp ho).resolve_left (fun x => e (x ▸ is_own))
      have le := (List.pairwise_cons.mp sorted).1 o later
      rw [(own o ho is_own).1] at le
      exact absurd le (others g (by simp) e)

/-- The end of a look: the default is coerced again where nothing is left (`priority` is that of nothing), except over a
current value. -/
def endOfALook (unset coerced : Nat) (h : Held) : Held :=
  if h.priority = unset ∧ h.overridden = false then { h with value := coerced } else h

/-- A look keeps a value that nothing gives. -/
theorem a_look_keeps_a_value_nothing_gives (h : Held) : look h [] = h := rfl

/-- The end of a look keeps a current value, whatever the coerced default is. -/
theorem the_end_of_a_look_keeps_a_current_value (unset coerced : Nat) (h : Held) (ho : h.overridden = true) :
    endOfALook unset coerced h = h := by
  simp [endOfALook, ho]

/-- So a look at a current value that nothing gives changes nothing: the edge, which does not tell it, is the look. -/
theorem a_current_value_nothing_gives_is_the_same_after_a_look (unset coerced : Nat) (h : Held) (ho : h.overridden = true) :
    endOfALook unset coerced (look h []) = h := by
  simp [look, endOfALook, ho]

/-! ## Rules that ask for classes above the element -/

/-- The activator of the element: on where an element above that can match has the classes of every part. -/
def active (has : Nat → Nat → Bool) (above : List Nat) (parts : List Nat) : Bool :=
  above.any (fun element => parts.all (fun part => has element part))

/-- The original: an activator for each element above, each the AND of an activator for each part, joined by an OR. -/
def original (has : Nat → Nat → Bool) (above : List Nat) (parts : List Nat) : Bool :=
  (above.map (fun element => (parts.map (has element)).all id)).any id

/-- One activator is the activators of the original. -/
theorem one_activator_is_the_activators_of_the_original (has : Nat → Nat → Bool) (above parts : List Nat) :
    active has above parts = original has above parts := by
  simp [active, original, List.any_map, List.all_map, Function.comp_def]

/-- The activators an element above tells, in order: the list with empty places where some stopped. -/
def told (below : List (Option Nat)) : List Nat := below.filterMap id

/-- An activator that begins to listen is told after all that listened before. -/
theorem a_new_activator_is_told_last (below : List (Option Nat)) (a : Nat) :
    told (below ++ [some a]) = told below ++ [a] := by
  simp [told, List.filterMap_append]

/-- An empty place is not told. -/
theorem an_empty_place_is_not_told (before after : List (Option Nat)) :
    told (before ++ none :: after) = told before ++ told after := by
  simp [told, List.filterMap_append]

/-- Taking the empty places out (`shorten`) keeps who is told and in which order. -/
def shorten (below : List (Option Nat)) : List (Option Nat) := (told below).map some

theorem shortening_keeps_the_order (below : List (Option Nat)) : told (shorten below) = told below := by
  simp [told, shorten, List.filterMap_map, Function.comp_def]

/-! ## Values of resource setters -/

/-- What changed for an element. -/
inductive Change where
  | resources
  | themeVariant

/-- Where an entry found its resource last: at a host it keeps, and whether the resource is the same for every theme
variant there. -/
structure Found where
  host : Bool
  invariant : Bool

/-- `ResourceEntry::look_up`: whether the entry looks the resource up again. -/
def looksUp (f : Found) : Change → Bool
  | .resources => true
  | .themeVariant => !(f.host && f.invariant)

/-- The expression of the original: it listens to the resources always, and to the theme variant unless it skips the
changes of a resource that is the same for every theme variant at the host it keeps. -/
def expressionLooksUp (skip : Bool) : Change → Bool
  | .resources => true
  | .themeVariant => !skip

/-- An entry looks its resource up exactly when the expression of the original does. -/
theorem an_entry_looks_up_when_the_expression_does (f : Found) (c : Change) :
    looksUp f c = expressionLooksUp (f.host && f.invariant) c := by
  cases c <;> rfl

/-- What an entry keeps before it looks up after a change. -/
def before (f : Found) : Change → Found
  | .resources => ⟨false, false⟩
  | .themeVariant => f

/-- A change of the resources forgets where the resource was found: it is looked up from the element again. -/
theorem a_change_of_resources_forgets_the_host (f : Found) : (before f .resources).host = false := rfl

/-! ## Animations of rules -/

/-- `tell_animations`: what the trigger of a rule is told when the rule is `on` and it was told `last`. -/
def tell (last : Option Bool) (on : Bool) : Option Bool := if last = some on then none else some on

/-- A trigger is told only where the rule turned since it was told last. -/
theorem a_trigger_is_told_only_a_turn (last : Option Bool) (on : Bool) :
    (tell last on).isSome = true ↔ last ≠ some on := by
  unfold tell
  split <;> simp_all

/-- What a trigger is told is the state of the rule. -/
theorem a_trigger_is_told_the_state (last : Option Bool) (on told : Bool) (h : tell last on = some told) : told = on := by
  unfold tell at h
  split at h <;> simp_all

/-! ## Changes of one class -/

/-- `StyleClassActivator::are_classes_matching`: the classes of the element that are among the names, counted, are at
least as many as the names (the original counts, so a name twice wants the class twice). -/
def classesMatch (classes names : List String) : Bool :=
  decide (names.length ≤ (classes.filter (fun c => decide (c ∈ names))).length)

/-- A class that is not one of the names, added anywhere or taken away, leaves the answer: the activator need not look
(`ClassMatch::names_class`). -/
theorem a_class_not_named_leaves_the_match (before after names : List String) (c : String) (h : c ∉ names) :
    classesMatch (before ++ c :: after) names = classesMatch (before ++ after) names := by
  simp [classesMatch, List.filter_append, h]

/-- The key of a part's state has the classes of its templated parent that its rules ask for (`asked`). A class whose bit
they do not ask for, added or taken away, leaves the key, so the state (`ignores_parent_class`). -/
theorem a_class_the_rules_do_not_ask_leaves_the_key (mask bit asked : BitVec 128) (h : bit &&& asked = 0#128) :
    (mask ||| bit) &&& asked = mask &&& asked ∧ (mask &&& ~~~bit) &&& asked = mask &&& asked := by
  constructor
  · rw [BitVec.and_or_distrib_right, h, BitVec.or_zero]
  · ext i hi
    have hb := congrArg (fun v => v.getLsbD i) h
    simp at hb
    simp only [BitVec.getElem_and, BitVec.getElem_not]
    by_cases ha : asked[i] <;> by_cases hm : mask[i] <;> simp_all

/-! ## Looks of combined activators -/

/-- `evaluate_and_record`: the value is recorded where none was. -/
def record (recorded : Option Bool) (value : Bool) : Option Bool :=
  match recorded with
  | some v => some v
  | none => some value

/-- Recording the same value again records nothing more: an evaluation right after a look at the inputs, which reads
the same values again, leaves what the look recorded. -/
theorem recording_again_records_nothing (recorded : Option Bool) (value : Bool) :
    record (record recorded value) value = record recorded value := by
  cases recorded <;> rfl

/-- `AndActivator::look_at_sources`: every input is looked at, and one that is off turns the result off. -/
def andLook (r : Bool) : List Bool → Bool
  | [] => r
  | v :: vs => andLook (if v then r else false) vs

/-- The look of an and activator is its evaluation, all inputs on. -/
theorem a_look_of_and_is_its_evaluation (looks : List Bool) : andLook true looks = looks.all id := by
  suffices h : ∀ r, andLook r looks = (r && looks.all id) by simpa using h true
  induction looks with
  | nil => intro r; simp [andLook]
  | cons v vs ih => intro r; cases v <;> simp [andLook, ih]

/-- `OrActivator::look_at_sources`: every input is looked at, and one that is on turns the result on. -/
def orLook (r : Bool) : List Bool → Bool
  | [] => r
  | v :: vs => orLook (if v then true else r) vs

/-- The look of an or activator is its evaluation: on without inputs, else where one input is on. -/
theorem a_look_of_or_is_its_evaluation (looks : List Bool) :
    orLook looks.isEmpty looks = (if looks.isEmpty then true else looks.any id) := by
  have h : ∀ r, orLook r looks = (r || looks.any id) := by
    induction looks with
    | nil => intro r; simp [orLook]
    | cons v vs ih => intro r; cases v <;> simp [orLook, ih]
  rw [h]; cases looks <;> simp

/-! ## Values told without a look -/

/-- A look at a property: its givers from the strongest, each with its value if it has one. -/
def lookFor (givers : List (Option Nat)) : Option Nat := givers.findSome? id

/-- The strongest giver is told without a look where it has a value. -/
theorem a_look_takes_the_strongest_giver (value : Nat) (weaker : List (Option Nat)) :
    lookFor (some value :: weaker) = some value := rfl

/-- Where nothing gives a value a look meets nothing, so the value ends. -/
theorem a_look_without_givers_ends_the_value : lookFor [] = none := rfl

end FerroLean.Src.FerroUIBase.StyleTurns
