/-!
  # FerroLean.Src.FerroUIBase.StyleTemplateList

  What a template gives an element, as a list of its own (`property_store/template_part.rs`), and the entries, binding
  expressions and effective values it stands for. The list is written out when something needs those; the laws say that
  nobody can tell when that happens: an element reads the same before and after, the entries are where they would be, and
  a change of the templated parent gives the same values and tells the same, before and after.
-/

namespace FerroLean.Src.FerroUIBase.StyleTemplateList

/-! ## The places of the items among the entries -/

/-- What came as an entry of the frame of the template (`false`), of all that came. -/
def entriesOf {α : Type} : List (Bool × α) → List α
  | [] => []
  | (true, _) :: rest => entriesOf rest
  | (false, a) :: rest => a :: entriesOf rest

/-- What came as an item of the list (`true`), each with the number of entries there were (`Item::at`). -/
def itemsOf {α : Type} (n : Nat) : List (Bool × α) → List (Nat × α)
  | [] => []
  | (true, a) :: rest => (n, a) :: itemsOf n rest
  | (false, _) :: rest => itemsOf (n + 1) rest

def insertAt {α : Type} : Nat → α → List α → List α
  | 0, a, l => a :: l
  | _ + 1, a, [] => [a]
  | n + 1, a, x :: l => x :: insertAt n a l

/-- `ValueFrameBase::add_at`: from the last to the first, each at its place among the entries that are there. -/
def addAt {α : Type} : List (Nat × α) → List α → List α
  | [], own => own
  | (n, a) :: rest, own => insertAt n a (addAt rest own)

theorem places_count_what_is_before {α : Type} (x : α) (h : List (Bool × α)) :
    ∀ (n : Nat) (l : List α), addAt (itemsOf (n + 1) h) (x :: l) = x :: addAt (itemsOf n h) l := by
  induction h with
  | nil => intro n l; rfl
  | cons e rest ih =>
    intro n l
    obtain ⟨b, a⟩ := e
    cases b with
    | true => simp only [itemsOf, addAt, ih, insertAt]
    | false => simp only [itemsOf, ih]

/-- The entries of the frame, after the list is written out, are in the order in which the template gave them. -/
theorem written_out_in_the_order_it_came {α : Type} (h : List (Bool × α)) :
    addAt (itemsOf 0 h) (entriesOf h) = h.map (·.2) := by
  induction h with
  | nil => rfl
  | cons e rest ih =>
    obtain ⟨b, a⟩ := e
    cases b with
    | true => simp only [itemsOf, entriesOf, addAt, insertAt, ih, List.map_cons]
    | false => simp only [itemsOf, entriesOf, places_count_what_is_before, ih, List.map_cons]

/-! ## The values -/

/-- One property: its value, where it has one, and the property of the templated parent it follows. -/
structure Item where
  id : Nat
  value : Option Int
  source : Option Nat

structure Change where
  id : Nat
  old : Int
  new : Int

/-- The value the list gives a property. -/
def given (items : List Item) (p : Nat) : Option Int := (items.find? (fun i => i.id == p)).bind (·.value)

/-- A value is read from a local one, then from what the template gives (`items`), then from what is weaker. -/
def read (cover : Nat → Option Int) (below : Nat → Int) (items : Nat → Option Int) (p : Nat) : Int :=
  (cover p).getD ((items p).getD (below p))

/-- An item takes the value `v` of the property `src` of the templated parent, if it follows that. -/
def takes (src : Nat) (v : Int) (i : Item) : Item :=
  if i.source = some src ∧ i.value.isSome then { i with value := some v } else i

/-- What an item tells then: nothing where the value is the same or a local one covers it. -/
def tells (cover : Nat → Option Int) (src : Nat) (v : Int) (i : Item) : List Change :=
  match i.value with
  | some old => if i.source = some src ∧ old ≠ v ∧ cover i.id = none then [⟨i.id, old, v⟩] else []
  | none => []

/-- One expression publishes: the store has the value for its property from then on, and tells it. -/
def publishes (cover : Nat → Option Int) (src : Nat) (v : Int) (s : (Nat → Option Int) × List Change) (i : Item) :
    (Nat → Option Int) × List Change :=
  if i.source = some src ∧ i.value.isSome then
    (fun p => if p = i.id then some v else s.1 p,
      s.2 ++ match s.1 i.id with
        | some old => if old ≠ v ∧ cover i.id = none then [⟨i.id, old, v⟩] else []
        | none => [])
  else s

theorem publishing_tells_what_the_items_tell (cover : Nat → Option Int) (src : Nat) (v : Int) (items : List Item) :
    ∀ (values : Nat → Option Int) (told : List Change), (items.map (·.id)).Nodup → (∀ i ∈ items, values i.id = i.value) →
      (items.foldl (publishes cover src v) (values, told)).2 = told ++ items.flatMap (tells cover src v) := by
  induction items with
  | nil => intro values told _ _; simp
  | cons i rest ih =>
    intro values told one same
    have here : values i.id = i.value := same i (by simp)
    have others : ∀ j ∈ rest, j.id ≠ i.id := by
      intro j hj e
      have := (List.nodup_cons.mp one).1
      exact this (List.mem_map.mpr ⟨j, hj, e⟩)
    have one' := (List.nodup_cons.mp one).2
    by_cases h : i.source = some src ∧ i.value.isSome
    · obtain ⟨old, hold⟩ := Option.isSome_iff_exists.mp h.2
      have step : publishes cover src v (values, told) i
          = (fun p => if p = i.id then some v else values p, told ++ tells cover src v i) := by
        simp [publishes, tells, h.1, here, hold]
      rw [List.foldl_cons, step, ih _ _ one' (fun j hj => by simp [others j hj, same j (by simp [hj])])]
      simp [List.flatMap_cons, List.append_assoc]
    · have step : publishes cover src v (values, told) i = (values, told) := by simp only [publishes, ite_eq_right h]
      have silent : tells cover src v i = [] := by
        unfold tells
        split
        · rename_i old hold
          have : ¬ i.source = some src := fun s => h ⟨s, by simp [hold]⟩
          simp [this]
        · rfl
      rw [List.foldl_cons, step, ih _ _ one' (fun j hj => same j (by simp [hj]))]
      simp [List.flatMap_cons, silent]

theorem publishing_gives_what_the_items_have (cover : Nat → Option Int) (src : Nat) (v : Int) (items : List Item) (p : Nat) :
    ∀ (values : Nat → Option Int) (told : List Change), (items.map (·.id)).Nodup → (∀ i ∈ items, values i.id = i.value) →
      (items.foldl (publishes cover src v) (values, told)).1 p
        = match items.find? (fun i => i.id == p) with
          | some i => (takes src v i).value
          | none => values p := by
  induction items with
  | nil => intro values told _ _; rfl
  | cons i rest ih =>
    intro values told one same
    have here : values i.id = i.value := same i (by simp)
    have others : ∀ j ∈ rest, j.id ≠ i.id := by
      intro j hj e
      have := (List.nodup_cons.mp one).1
      exact this (List.mem_map.mpr ⟨j, hj, e⟩)
    have one' := (List.nodup_cons.mp one).2
    have none_else : p = i.id → rest.find? (fun j => j.id == p) = none := by
      intro e
      rw [List.find?_eq_none]
      intro j hj
      simp [e, others j hj]
    by_cases h : i.source = some src ∧ i.value.isSome
    · have step : (publishes cover src v (values, told) i).1 = fun p => if p = i.id then some v else values p := by
        simp only [publishes, ite_eq_left h]
      rw [List.foldl_cons, show publishes cover src v (values, told) i
        = ((publishes cover src v (values, told) i).1, (publishes cover src v (values, told) i).2) from rfl, step,
        ih _ _ one' (fun j hj => by simp [others j hj, same j (by simp [hj])])]
      by_cases e : p = i.id
      · have it : takes src v i = { i with value := some v } := by simp only [takes, ite_eq_left h]
        rw [none_else e]
        simp [e, it]
      · have ne : (i.id == p) = false := by simpa using fun x : i.id = p => e x.symm
        simp [ne, e]
    · have step : publishes cover src v (values, told) i = (values, told) := by simp only [publishes, ite_eq_right h]
      rw [List.foldl_cons, step, ih _ _ one' (fun j hj => same j (by simp [hj]))]
      by_cases e : p = i.id
      · have it : takes src v i = i := by simp only [takes, ite_eq_right h]
        rw [none_else e]
        simp [e, it, here]
      · have ne : (i.id == p) = false := by simpa using fun x : i.id = p => e x.symm
        simp [ne]

theorem an_item_keeps_its_property (src : Nat) (v : Int) (i : Item) : (takes src v i).id = i.id := by
  unfold takes; split <;> rfl

/-- A list has one item for a property: that stays when the templated parent changes. -/
theorem one_item_for_a_property (src : Nat) (v : Int) (items : List Item) :
    (items.map (takes src v)).map (·.id) = items.map (·.id) := by
  simp [List.map_map, Function.comp_def, an_item_keeps_its_property]

theorem the_value_after (src : Nat) (v : Int) (items : List Item) (p : Nat) :
    given (items.map (takes src v)) p
      = match items.find? (fun i => i.id == p) with
        | some i => (takes src v i).value
        | none => none := by
  unfold given
  rw [List.find?_map]
  simp only [Function.comp_def, an_item_keeps_its_property]
  cases items.find? (fun i => i.id == p) <;> rfl

/-- The law of the list: a property of the templated parent changes, and the list is written out before or after. The
values that are read and what is told are the same. -/
theorem written_out_before_or_after (cover : Nat → Option Int) (below : Nat → Int) (src : Nat) (v : Int)
    (items : List Item) (one : (items.map (·.id)).Nodup) (p : Nat) :
    read cover below (items.foldl (publishes cover src v) (given items, [])).1 p
        = read cover below (given (items.map (takes src v))) p
      ∧ (items.foldl (publishes cover src v) (given items, [])).2 = items.flatMap (tells cover src v) := by
  have same : ∀ i ∈ items, given items i.id = i.value := by
    intro i hi
    unfold given
    have : items.find? (fun j => j.id == i.id) = some i := by
      clear p
      induction items with
      | nil => cases hi
      | cons j rest ih =>
        rcases List.mem_cons.mp hi with e | hi
        · simp [e]
        · have ne : j.id ≠ i.id := fun e => (List.nodup_cons.mp one).1 (List.mem_map.mpr ⟨i, hi, e.symm⟩)
          simp [ne, ih (List.nodup_cons.mp one).2 hi]
    simp [this]
  refine ⟨?_, by simpa using publishing_tells_what_the_items_tell cover src v items (given items) [] one same⟩
  have := publishing_gives_what_the_items_have cover src v items p (given items) [] one same
  simp only [read]
  rw [this, the_value_after]
  cases h : items.find? (fun i => i.id == p) with
  | some i => rfl
  | none => simp [given, h]

/-- A rule of a style that is stronger than a template is not seen where the list is asked first, which gives the weaker value. So the item is marked
while such a rule stands over it (`TemplatePart::covered`). -/
theorem a_stronger_rule_is_not_seen_by_the_list :
    ∃ (items : List Item) (strong : Int), read (fun _ => none) (fun _ => strong) (given items) 0 ≠ strong :=
  ⟨[⟨0, some 1, none⟩], 2, by decide⟩

/-- What is read of a property that has an item: the value of the item, unless a rule stands over it. Then, and where the item has no value yet, the
value that the strongest rule gives (`rules`), or what is weaker (`below`). -/
def readMarked (covered : Bool) (item rules : Option Int) (below : Int) : Int :=
  if covered then rules.getD below else item.getD (rules.getD below)

/-- What the entries give: a rule that is stronger than a template, the template, a rule that always holds. -/
def readEntries (strong item weak : Option Int) (below : Int) : Int :=
  strong.getD (item.getD (weak.getD below))

/-- The state gives the value of the strongest rule. -/
def strongest (strong weak : Option Int) : Option Int :=
  match strong with
  | some value => some value
  | none => weak

/-- An item that is marked as long as a stronger rule is on is read as the entries are. -/
theorem a_marked_item_is_read_as_an_entry (strong item weak : Option Int) (below : Int) :
    readMarked strong.isSome item (strongest strong weak) below = readEntries strong item weak below := by
  cases strong <;> cases item <;> cases weak <;> rfl

/-- What is told of a property: nothing where the value stays. -/
def toldOf (old new : Int) : List (Int × Int) := if old = new then [] else [(old, new)]

/-- The rules turn, and the item takes other values on the way: what is told in the end is what the entries tell. -/
theorem a_turn_of_the_rules_is_told_as_with_entries (strong strong' item item' weak weak' : Option Int) (below : Int) :
    toldOf (readMarked strong.isSome item (strongest strong weak) below) (readMarked strong'.isSome item' (strongest strong' weak') below)
      = toldOf (readEntries strong item weak below) (readEntries strong' item' weak' below) := by
  rw [a_marked_item_is_read_as_an_entry, a_marked_item_is_read_as_an_entry]

/-- The item goes on taking the value of the templated parent under the rule, and nobody hears of it. -/
theorem an_item_under_a_rule_is_silent (item item' rules : Option Int) (below : Int) :
    toldOf (readMarked true item rules below) (readMarked true item' rules below) = [] := by
  simp [toldOf, readMarked]

/-- An item that covers what a local value hides tells nothing, and is read when the local value goes. -/
theorem a_covered_item_is_silent (cover : Nat → Option Int) (src : Nat) (v : Int) (i : Item) (h : cover i.id ≠ none) :
    tells cover src v i = [] := by
  unfold tells
  split
  · simp [h]
  · rfl

end FerroLean.Src.FerroUIBase.StyleTemplateList
