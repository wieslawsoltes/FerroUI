/-!
  # FerroLean.Src.FerroUIBase.SharedBoxes

  Values that are the same for every object that has them have one box for the thread (`src/FerroUI.Base/property_store/shared_boxes.rs`): the
  members of an enumeration, and the default values of properties.

  * A member asked for again is the same box, whatever was asked for between.
  * A default value is kept with the generation of the metadata it is of. The metadata may change while it is read, on this thread or on another:
    a value is kept where the generation is the same before and after, so what is kept is always that of its generation.
-/

namespace FerroLean.Src.FerroUIBase.SharedBoxes

/-! ## The members of an enumeration -/

structure Boxes where
  /-- The key and the box of each. -/
  boxes : List (Nat × Nat) := []
  next : Nat := 0

def find (key : Nat) : List (Nat × Nat) → Option Nat
  | [] => none
  | (known, box) :: rest => if known = key then some box else find key rest

/-- `enum_member`. -/
def member (s : Boxes) (key : Nat) : Nat × Boxes := match find key s.boxes with
  | some box => (box, s)
  | none => (s.next, ⟨(key, s.next) :: s.boxes, s.next + 1⟩)

theorem asked_where_it_is (s : Boxes) (key box : Nat) (there : find key s.boxes = some box) : (member s key).1 = box := by
  simp [member, there]

theorem there_after_it_was_asked (s : Boxes) (key : Nat) : find key (member s key).2.boxes = some (member s key).1 := by
  cases found : find key s.boxes with
  | some box => simp [member, found]
  | none => simp [member, found, find]

theorem what_is_there_stays (s : Boxes) (key box other : Nat) (there : find key s.boxes = some box) :
    find key (member s other).2.boxes = some box := by
  cases found : find other s.boxes with
  | some known => simpa [member, found] using there
  | none =>
    by_cases same : other = key
    · rw [same, there] at found; exact absurd found (by simp)
    · simpa [member, found, find, same] using there

/-- A member asked for again is the same box. -/
theorem the_same_box_again (s : Boxes) (key : Nat) (others : List Nat) :
    (member (others.foldl (fun s other => (member s other).2) (member s key).2) key).1 = (member s key).1 := by
  have all : ∀ (others : List Nat) (s : Boxes) (box : Nat), find key s.boxes = some box →
      find key (others.foldl (fun s other => (member s other).2) s).boxes = some box := by
    intro others
    induction others with
    | nil => intro s box there; exact there
    | cons other rest ih => intro s box there; exact ih _ box (what_is_there_stays s key box other there)
  exact asked_where_it_is _ key _ (all others _ _ (there_after_it_was_asked s key))

/-! ## Default values -/

structure Kept where
  generation : Nat
  value : Nat

/-- `default_value`, for one property and class. `truth` is the value in each generation. The call begins at `now`, reads the metadata at `read`, and
looks at the generation again at `after`. -/
def ask (truth : Nat → Nat) (now read after : Nat) (kept : Option Kept) : Nat × Option Kept :=
  if (kept.map (·.generation)) = some now then ((kept.map (·.value)).getD 0, kept)
  else (truth read, if after = now then some ⟨now, truth read⟩ else kept)

/-- What is kept is the value of its generation. -/
def Right (truth : Nat → Nat) (kept : Option Kept) : Prop := ∀ one, kept = some one → one.value = truth one.generation

theorem what_is_kept_is_right (truth : Nat → Nat) (now read after : Nat) (kept : Option Kept) (from_ : now ≤ read) (to : read ≤ after)
    (right : Right truth kept) : Right truth (ask truth now read after kept).2 := by
  unfold ask
  split
  · exact right
  · show Right truth (if after = now then some ⟨now, truth read⟩ else kept)
    split
    · rename_i same
      intro one is
      have first : read = now := by omega
      cases is
      show truth read = truth now
      rw [first]
    · exact right

/-- Whoever asks gets the value of a generation there was during the call. -/
theorem the_answer_is_of_the_call (truth : Nat → Nat) (now read after : Nat) (kept : Option Kept) (from_ : now ≤ read) (to : read ≤ after)
    (right : Right truth kept) : ∃ generation, now ≤ generation ∧ generation ≤ after ∧ (ask truth now read after kept).1 = truth generation := by
  cases kept with
  | none => exact ⟨read, from_, to, by simp [ask]⟩
  | some one =>
    by_cases same : one.generation = now
    · exact ⟨now, Nat.le_refl now, Nat.le_trans from_ to, by simp [ask, same, right one rfl]⟩
    · exact ⟨read, from_, to, by simp [ask, same]⟩

/-- Counterexample: a value kept with the generation there is after it was read is not that of its generation where the metadata changed meanwhile. -/
theorem kept_with_a_later_generation_it_is_wrong :
    ∃ (truth : Nat → Nat) (read after : Nat), read ≤ after ∧ ¬ Right truth (some ⟨after, truth read⟩) :=
  ⟨id, 1, 2, by decide, fun right => absurd (right _ rfl) (by decide)⟩

end FerroLean.Src.FerroUIBase.SharedBoxes
