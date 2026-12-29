/-!
  # FerroLean.Src.FerroUICompositor.ItemRuns

  How the drawing items of a visual are told to the server (`src/FerroUI.Compositor/item_runs.rs`): as runs of neighbours of
  the list the server has, and new ones. The list a visual has is written here item by item, each by where it is in the list of the server,
  `none` for a new one. The runs are that list after any changes, and the server has it after it read what is written.

  Trusted: the search for the run with a place (`partition_point`) finds the run a walk from the first one finds; a list has fewer than
  2^32 - 1 items.
-/

namespace FerroLean.Src.FerroUICompositor.ItemRuns

/-- `count` items from `start` on in the list of the server; `none` for new ones (`ItemRun::NEW`). -/
structure Run where
  start : Option Nat
  count : Nat

abbrev Items := List (Option Nat)

/-- `ItemRun::part`. -/
def Run.part (r : Run) (first count : Nat) : Run := ⟨r.start.map (· + first), count⟩

def Run.items (r : Run) : Items :=
  match r.start with
  | some start => (List.range' start r.count).map some
  | none => List.replicate r.count none

/-- The runs item by item. -/
def items (runs : List Run) : Items := runs.flatMap Run.items

/-- `push`: the runs are kept from the last one to the first, so that the last one is at hand. -/
def push : List Run → Run → List Run
  | [], r => if r.count = 0 then [] else [r]
  | last :: before, r =>
    if (last.part last.count 0).start = r.start then ⟨last.start, last.count + r.count⟩ :: before
    else if r.count = 0 then last :: before
    else r :: last :: before

/-- The items of runs that are kept from the last to the first. -/
def made (runs : List Run) : Items := items runs.reverse

theorem made_cons (r : Run) (runs : List Run) : made (r :: runs) = made runs ++ r.items := by
  simp [made, items]

theorem no_items (r : Run) (h : r.count = 0) : r.items = [] := by
  obtain ⟨start, count⟩ := r
  subst h
  cases start <;> rfl

/-- A run is added to the end, whether it becomes one with the last run or not. -/
theorem made_push (runs : List Run) (r : Run) : made (push runs r) = made runs ++ r.items := by
  cases runs with
  | nil =>
    show made (if r.count = 0 then [] else [r]) = _
    split
    · next h => rw [no_items r h, List.append_nil]
    · exact made_cons r []
  | cons last before =>
    show made (if (last.part last.count 0).start = r.start then ⟨last.start, last.count + r.count⟩ :: before
      else if r.count = 0 then last :: before else r :: last :: before) = _
    split
    · next same =>
      rw [made_cons, made_cons, List.append_assoc]
      congr 1
      obtain ⟨start, count⟩ := last
      obtain ⟨other, more⟩ := r
      simp only [Run.part] at same
      subst same
      cases start with
      | none => simp [Run.items]
      | some start => simp [Run.items, ← List.map_append]
    · split
      · next h => rw [no_items r h, List.append_nil]
      · exact made_cons r _

theorem items_part (r : Run) (first count : Nat) (h : first + count ≤ r.count) :
    (r.part first count).items = (r.items.drop first).take count := by
  obtain ⟨start, all⟩ := r
  have fits : min count (all - first) = count := by have h : first + count ≤ all := h; omega
  cases start with
  | none => simp [Run.part, Run.items, fits]
  | some start =>
    have taken : (List.range' (start + first) (all - first)).take count = List.range' (start + first) count := by
      rw [List.take_range'_of_length_ge (by omega)]
    simp [Run.part, Run.items, ← List.map_drop, ← List.map_take, List.drop_range', taken]

theorem length_items (r : Run) : r.items.length = r.count := by
  obtain ⟨start, count⟩ := r
  cases start <;> simp [Run.items]

/-- `stay`: the runs at the places `first` to `first + count` of the list go on at the end of `runs`. The runs before the place are passed over. -/
def stay (runs : List Run) : List Run → Nat → Nat → List Run
  | [], _, _ => runs
  | r :: rest, first, count =>
    if r.count ≤ first then stay runs rest (first - r.count) count
    else if count = 0 then runs
    else
      let taken := min (r.count - first) count
      stay (push runs (r.part first taken)) rest 0 (count - taken)

theorem made_stay (before : List Run) : ∀ (runs : List Run) (first count : Nat),
    made (stay runs before first count) = made runs ++ ((items before).drop first).take count := by
  induction before with
  | nil => intro runs first count; simp [stay, items]
  | cons r rest ih =>
    intro runs first count
    have split : items (r :: rest) = r.items ++ items rest := by simp [items]
    have length := length_items r
    unfold stay
    split
    · next h =>
      rw [ih, split, List.drop_append, List.drop_of_length_le (l := r.items) (by omega), List.nil_append, length]
    · next h =>
      split
      · next none => simp [none]
      · next some =>
        show made (stay _ rest 0 _) = _
        rw [ih, made_push, split, List.drop_append, items_part r _ _ (by omega), List.drop_zero, List.append_assoc]
        congr 1
        have here : (r.items.drop first).length = r.count - first := by rw [List.length_drop, length]
        have none : first - r.items.length = 0 := by omega
        rw [none, List.drop_zero, List.take_append, here]
        congr 1
        · rcases Nat.le_total (r.count - first) count with le | le
          · rw [Nat.min_eq_left le, List.take_of_length_le (by omega), List.take_of_length_le (by omega)]
          · rw [Nat.min_eq_right le]
        · congr 1
          omega

/-- What is at a place of the list before: an item the server has, or one that is new for it still. A place that is not in it is a new item. -/
def at_ (list : Items) (place : Option Nat) : Option Nat := (place.bind (list[·]?)).join

/-- Other items at the places `range` of the list. -/
structure Edit where
  first : Nat
  last : Nat
  items : List (Option Nat)

/-- The list with the changes made in it, from the place `at` on. -/
def changed (list : Items) : Nat → List Edit → Items
  | place, [] => list.drop place
  | place, e :: rest => (list.drop place).take (e.first - place) ++ e.items.map (at_ list) ++ changed list e.last rest

/-- One item of the list, as a run (`run_at`, `part`). -/
def one (before : List Run) (place : Option Nat) : Run := ⟨at_ (items before) place, 1⟩

/-- `ItemRuns::replace`. -/
def replaced (before : List Run) : List Run → Nat → List Edit → List Run
  | runs, place, [] => stay runs before place ((items before).length - place)
  | runs, place, e :: rest =>
    replaced before ((e.items.map (one before)).foldl push (stay runs before place (e.first - place))) e.last rest

theorem made_pushed (before : List Run) (places : List (Option Nat)) : ∀ runs : List Run,
    made ((places.map (one before)).foldl push runs) = made runs ++ places.map (at_ (items before)) := by
  induction places with
  | nil => intro runs; simp
  | cons place rest ih =>
    intro runs
    rw [List.map_cons, List.foldl_cons, ih, made_push, List.map_cons, List.append_assoc]
    congr 1
    show (one before place).items ++ _ = _
    unfold one
    cases at_ (items before) place <;> simp [Run.items]

theorem made_replaced (before : List Run) (edits : List Edit) : ∀ (runs : List Run) (place : Nat),
    made (replaced before runs place edits) = made runs ++ changed (items before) place edits := by
  induction edits with
  | nil =>
    intro runs place
    rw [replaced, made_stay, changed, List.take_of_length_le (by rw [List.length_drop]; exact Nat.le_refl _)]
  | cons e rest ih =>
    intro runs place
    rw [replaced, ih, made_pushed, made_stay, changed]
    simp only [List.append_assoc]

/-- The runs after a change are the list with that change made in it: an item that stays or moves is told by where it is in the list of the
server, whatever changes came before, and one that is new for the server stays new. -/
theorem the_runs_are_the_list_after_every_change (before : List Run) (edits : List Edit) :
    items (replaced before [] 0 edits).reverse = changed (items before) 0 edits :=
  made_replaced before edits [] 0

/-- What is written for a list of which the server has `first` items at the start and all behind the next `remove` of them. -/
structure Written where
  first : Nat
  remove : Nat
  runs : List Run

/-- The run at the start of both lists, if there is one, and the others. -/
def without_first : List Run → Nat × List Run
  | ⟨some 0, count⟩ :: rest => (count, rest)
  | runs => (0, runs)

/-- The run at the end of both lists, if there is one, and the others. -/
def without_last (sent : Nat) (runs : List Run) : Nat × List Run :=
  match runs.getLast? with
  | some ⟨some start, count⟩ => if start + count = sent then (count, runs.dropLast) else (0, runs)
  | _ => (0, runs)

/-- `ItemRuns::write`, for a server with `sent` items. -/
def written (sent : Nat) (runs : List Run) : Written :=
  let (first, rest) := without_first runs
  let (last, middle) := without_last sent rest
  ⟨first, sent - first - last, middle⟩

/-- The list the server has after it put the runs it read (`read_runs`) in place of the range. -/
def received (sent : Nat) (w : Written) : Items :=
  (List.range' 0 w.first).map some ++ items w.runs ++ (List.range' (w.first + w.remove) (sent - (w.first + w.remove))).map some

theorem items_without_first (runs : List Run) :
    items runs = (List.range' 0 (without_first runs).1).map some ++ items (without_first runs).2 := by
  unfold without_first
  split
  · simp [items, Run.items]
  · simp

theorem items_without_last (sent : Nat) (runs : List Run) : (without_last sent runs).1 ≤ sent ∧
    items runs = items (without_last sent runs).2 ++
      (List.range' (sent - (without_last sent runs).1) (without_last sent runs).1).map some := by
  unfold without_last
  split
  · next start count is =>
    split
    · next ends =>
      refine ⟨by simp only; omega, ?_⟩
      have begins : sent - count = start := by omega
      obtain ⟨before, rfl⟩ := List.getLast?_eq_some_iff.mp is
      simp [items, Run.items, begins]
    · simp
  · simp

/-- The server has the list there is, after it read what is written of it: no item of the list it had is in the list twice. -/
theorem the_server_has_the_list (sent : Nat) (runs : List Run) (once : ∀ place, (items runs).count (some place) ≤ 1) :
    received sent (written sent runs) = items runs := by
  have first := items_without_first runs
  obtain ⟨fits, last⟩ := items_without_last sent (without_first runs).2
  simp only [received, written]
  generalize (without_first runs).1 = f at *
  generalize without_last sent (without_first runs).2 = w at *
  obtain ⟨l, middle⟩ := w
  rw [last] at first
  dsimp only at first fits
  have apart : f + l ≤ sent ∨ l = 0 := by
    rcases Nat.eq_zero_or_pos l with none | has
    · exact .inr none
    · refine .inl (Nat.le_of_not_lt fun over => ?_)
      have twice := once (sent - l)
      rw [first, List.count_append, List.count_append] at twice
      have a : 0 < ((List.range' 0 f).map Option.some).count (some (sent - l)) :=
        List.count_pos_iff.mpr (List.mem_map.mpr ⟨_, List.mem_range'_1.mpr (by omega), rfl⟩)
      have b : 0 < ((List.range' (sent - l) l).map Option.some).count (some (sent - l)) :=
        List.count_pos_iff.mpr (List.mem_map.mpr ⟨_, List.mem_range'_1.mpr (by omega), rfl⟩)
      omega
  rw [first, List.append_assoc]
  rcases apart with fit | none
  · have start : f + (sent - f - l) = sent - l := by omega
    have count : sent - (sent - l) = l := by omega
    rw [start, count]
  · subst none
    have count : sent - (f + (sent - f - 0)) = 0 := by omega
    rw [count]
    rfl

end FerroLean.Src.FerroUICompositor.ItemRuns
