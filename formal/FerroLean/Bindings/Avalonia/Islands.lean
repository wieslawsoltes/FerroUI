/-!
  # FerroLean.Bindings.Avalonia.Islands

  Islands, proven before their code: one .NET object for all elements that hang together, which alone has the weak handle
  and the finalizer. Each member refers to its island and the island to its members, so the collector sees one thing.

  What hangs together is a **link**: parent and child in the visual or the logical tree, and an element and the one it
  inherits from. With the official packages both ends of a link refer to each other, so a link keeps in both directions.
  All else is a **reference**, which keeps in one direction, and .NET has it already: a value that is an element, a part
  and its templated parent, a handler, a binding, a field of the application.

  1. As long as the islands are exactly the parts that hang together, an element is kept in the same cases as with the
     official packages (`islands_keep_what_the_official_packages_keep`).
  2. Joining two islands when a link comes, and giving a part an island of its own when its last link goes, keeps them
     exact (`every_tree_has_its_islands`).
  3. Islands that are too large keep too much for a while; islands that are too small lose objects.
-/

namespace FerroLean.Bindings.Avalonia.Islands

abbrev Links := List (Nat × Nat)

/-- Two elements hang together: by links, whatever their direction. -/
inductive Together (links : Links) : Nat → Nat → Prop where
  | same (x) : Together links x x
  | link {x y z} (h : (x, y) ∈ links ∨ (y, x) ∈ links) (rest : Together links y z) : Together links x z

variable {links more : Links} {x y z a b : Nat}

theorem chain (h : Together links x y) (g : Together links y z) : Together links x z := by
  induction h with
  | same => exact g
  | link l _ ih => exact .link l (ih g)

theorem turned (h : Together links x y) : Together links y x := by
  induction h with
  | same => exact .same _
  | link l _ ih => exact chain ih (.link l.symm (.same _))

theorem with_more_links (sub : ∀ l, l ∈ links → l ∈ more) (h : Together links x y) : Together more x y := by
  induction h with
  | same => exact .same _
  | link l _ ih => exact .link (l.imp (sub _) (sub _)) ih

/-- One link more or less: who hangs together with it does so without it, or by way of it. -/
theorem together_with_one_link (only : ∀ l, l ∈ more → l = (a, b) ∨ l ∈ links) (h : Together more x y) :
    Together links x y ∨ (Together links x a ∧ Together links b y) ∨ (Together links x b ∧ Together links a y) := by
  induction h with
  | same => exact .inl (.same _)
  | @link x w y l _ ih =>
    have first : Together links x w ∨ (x = a ∧ w = b) ∨ (x = b ∧ w = a) := by
      rcases l with l | l
      · rcases only _ l with e | e
        · exact .inr (.inl (by simpa using e))
        · exact .inl (.link (.inl e) (.same _))
      · rcases only _ l with e | e
        · exact .inr (.inr (by simp only [Prod.mk.injEq] at e; exact ⟨e.2, e.1⟩))
        · exact .inl (.link (.inr e) (.same _))
    rcases first with s | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩
    · rcases ih with i | ⟨i, j⟩ | ⟨i, j⟩
      · exact .inl (chain s i)
      · exact .inr (.inl ⟨chain s i, j⟩)
      · exact .inr (.inr ⟨chain s i, j⟩)
    · rcases ih with i | ⟨_, j⟩ | ⟨_, j⟩
      · exact .inr (.inl ⟨.same _, i⟩)
      · exact .inr (.inl ⟨.same _, j⟩)
      · exact .inl j
    · rcases ih with i | ⟨_, j⟩ | ⟨_, j⟩
      · exact .inr (.inr ⟨.same _, i⟩)
      · exact .inl j
      · exact .inr (.inr ⟨.same _, j⟩)

/-- The islands are the parts that hang together: no larger and no smaller. -/
def Exact (links : Links) (island : Nat → Nat) : Prop := ∀ x y, island x = island y ↔ Together links x y

/-- A link comes: the island of `b` is joined to the one of `a`. -/
def join (island : Nat → Nat) (a b : Nat) : Nat → Nat := fun x => if island x = island b then island a else island x

/-- The last link of a part goes: its members, which FerroUI lists, get a new island. -/
def split (island : Nat → Nat) (leaves : Nat → Bool) (new : Nat) : Nat → Nat := fun x => if leaves x then new else island x

theorem join_keeps_the_islands (island : Nat → Nat) (h : Exact links island) (a b : Nat) :
    Exact ((a, b) :: links) (join island a b) := by
  have old : ∀ {x y}, Together links x y → Together ((a, b) :: links) x y := fun t => with_more_links (fun _ m => List.mem_cons_of_mem _ m) t
  have by_ : Together ((a, b) :: links) a b := .link (.inl (List.mem_cons_self ..)) (.same _)
  intro x y
  constructor
  · intro e
    unfold join at e
    split at e <;> split at e
    · rename_i p q; exact old ((h x y).mp (p.trans q.symm))
    · rename_i p _; exact chain (old ((h x b).mp p)) (chain (turned by_) (old ((h a y).mp e)))
    · rename_i _ q; exact chain (old ((h x a).mp e)) (chain by_ (old ((h b y).mp q.symm)))
    · exact old ((h x y).mp e)
  · intro t
    have e := together_with_one_link (links := links) (a := a) (b := b) (fun l m => by simpa using m) t
    unfold join
    rcases e with i | ⟨i, j⟩ | ⟨i, j⟩
    · rw [(h x y).mpr i]
    · have p := (h x a).mpr i; have q := (h b y).mpr j
      rw [← q, p]; simp
    · have p := (h x b).mpr i; have q := (h a y).mpr j
      rw [← q, p]; simp

theorem split_keeps_the_islands (island : Nat → Nat) (h : Exact more island) (a b new : Nat) (leaves : Nat → Bool)
    (fewer : ∀ l, l ∈ links → l ∈ more) (only : ∀ l, l ∈ more → l = (a, b) ∨ l ∈ links)
    (listed : ∀ x, leaves x = true ↔ Together links b x) (fresh : ∀ x, island x ≠ new) :
    Exact links (split island leaves new) := by
  intro x y
  unfold split
  by_cases p : leaves x = true <;> by_cases q : leaves y = true
  · simp only [p, q, ite_true, true_iff]
    exact chain (turned ((listed x).mp p)) ((listed y).mp q)
  · simp only [p, q, ite_true, Bool.false_eq_true, ite_false]
    refine ⟨fun e => absurd e.symm (fresh y), fun t => absurd ((listed y).mpr (chain ((listed x).mp p) t)) q⟩
  · simp only [p, q, ite_true, Bool.false_eq_true, ite_false]
    refine ⟨fun e => absurd e (fresh x), fun t => absurd ((listed x).mpr (chain ((listed y).mp q) (turned t))) p⟩
  · simp only [p, q, Bool.false_eq_true, ite_false]
    refine ⟨fun e => ?_, fun t => (h x y).mpr (with_more_links fewer t)⟩
    rcases together_with_one_link only ((h x y).mp e) with i | ⟨_, j⟩ | ⟨i, _⟩
    · exact i
    · exact absurd ((listed y).mpr j) q
    · exact absurd ((listed x).mpr (turned i)) p

/-- What can happen to a tree: a link comes, or goes with a part of its own. Links of several kinds between the same two
    elements are several links; only what hangs together after the last one is gone matters. -/
inductive Reached : Links → (Nat → Nat) → Prop where
  | start : Reached [] id
  | comes {links island} (a b : Nat) (h : Reached links island) : Reached ((a, b) :: links) (join island a b)
  | goes {more links island} (a b new : Nat) (leaves : Nat → Bool) (h : Reached more island) (fewer : ∀ l, l ∈ links → l ∈ more)
      (only : ∀ l, l ∈ more → l = (a, b) ∨ l ∈ links) (listed : ∀ x, leaves x = true ↔ Together links b x)
      (fresh : ∀ x, island x ≠ new) : Reached links (split island leaves new)

theorem every_tree_has_its_islands {island : Nat → Nat} (h : Reached links island) : Exact links island := by
  induction h with
  | start =>
    refine fun x y => ⟨fun e => ?_, fun t => ?_⟩
    · simp only [id] at e; subst e; exact .same _
    · cases t with
      | same => rfl
      | link l _ => simp at l
  | comes a b _ ih => exact join_keeps_the_islands _ ih a b
  | goes a b new leaves _ fewer only listed fresh ih => exact split_keeps_the_islands _ ih a b new leaves fewer only listed fresh

/-- What is kept: what somebody holds (a field of the application, a window that is shown), what is one with a kept one,
    and what a kept one refers to. -/
inductive Kept (held : Nat → Prop) (refers : Nat → Nat → Prop) (one : Nat → Nat → Prop) : Nat → Prop where
  | held {x : Nat} (h : held x) : Kept held refers one x
  | refers {x y : Nat} (k : Kept held refers one x) (r : refers x y) : Kept held refers one y
  | one {x y : Nat} (k : Kept held refers one x) (o : one x y) : Kept held refers one y

variable {held : Nat → Prop} {refers : Nat → Nat → Prop}

theorem kept_of_more {one other : Nat → Nat → Prop} (more : ∀ x y, one x y → other x y) (h : Kept held refers one x) :
    Kept held refers other x := by
  induction h with
  | held h => exact .held h
  | refers _ r ih => exact .refers ih r
  | one _ o ih => exact .one ih (more _ _ o)

/-- The one law that matters: a program cannot tell islands from the official packages. One leaf in a field keeps its whole
    tree, as its parent does there; a tree nobody holds goes as a whole. -/
theorem islands_keep_what_the_official_packages_keep {island : Nat → Nat} (h : Exact links island) (x : Nat) :
    Kept held refers (fun x y => island x = island y) x ↔ Kept held refers (Together links) x :=
  ⟨kept_of_more fun x y e => (h x y).mp e, kept_of_more fun x y t => (h x y).mpr t⟩

/-- An island that is too large never loses an object: so a split may wait for the end of the frame, and what is made in a
    frame may lie in one island until then. -/
theorem larger_islands_lose_nothing {island : Nat → Nat} (large : ∀ x y, Together links x y → island x = island y)
    (k : Kept held refers (Together links) x) : Kept held refers (fun x y => island x = island y) x :=
  kept_of_more large k

/-- An island that is too small does: a child of a window that is shown has no .NET object any more. -/
theorem smaller_islands_lose_objects :
    Kept (· = 1) (fun _ _ => False) (Together [(1, 2)]) 2 ∧ ¬ Kept (· = 1) (fun _ _ => False) (fun x y : Nat => x = y) 2 := by
  refine ⟨.one (.held rfl) (.link (.inl (by simp)) (.same _)), fun k => ?_⟩
  have only : ∀ x, Kept (· = 1) (fun _ _ => False) (fun x y : Nat => x = y) x → x = 1 := by
    intro x k
    induction k with
    | held h => exact h
    | refers _ r _ => exact r.elim
    | one _ o ih => exact o ▸ ih
  exact absurd (only 2 k) (by decide)

/-- A reference is no link. A tool tip (2) that the application holds does not keep the element (1) that shows it; with one
    island for both it would, for as long as the tool tip lives. -/
theorem a_reference_must_not_join :
    ¬ Kept (· = 2) (fun x y => x = 1 ∧ y = 2) (fun x y : Nat => x = y) 1 ∧ Kept (· = 2) (fun x y => x = 1 ∧ y = 2) (Together [(1, 2)]) 1 := by
  refine ⟨fun k => ?_, .one (.held rfl) (.link (.inr (by simp)) (.same _))⟩
  have only : ∀ x, Kept (· = 2) (fun x y => x = 1 ∧ y = 2) (fun x y : Nat => x = y) x → x = 2 := by
    intro x k
    induction k with
    | held h => exact h
    | refers _ r _ => exact r.2
    | one _ o ih => exact o ▸ ih
  exact absurd (only 1 k) (by decide)

/-- Who names an element by its island and its place there finds another one after the part has moved; who names it by its
    record, where the island is written, finds it. The forms of objects that are values name their holder. -/
structure Directory where
  /-- The island and the place of a record. -/
  place : Nat → Nat × Nat
  members : Nat → Nat → Option Nat

def Directory.byPlace (d : Directory) (name : Nat × Nat) : Option Nat := d.members name.1 name.2
def Directory.byRecord (d : Directory) (record : Nat) : Option Nat := d.byPlace (d.place record)

/-- Every record is where its place says. -/
def Directory.Right (d : Directory) : Prop := ∀ r, d.byRecord r = some r

/-- The element `r` moves to a place that nobody has. -/
def Directory.move (d : Directory) (r : Nat) (to_ : Nat × Nat) : Directory where
  place x := if x = r then to_ else d.place x
  members i p := if (i, p) = to_ then some r else if (i, p) = d.place r then none else d.members i p

theorem names_by_record_survive_a_move (d : Directory) (h : d.Right) (r : Nat) (to_ : Nat × Nat) (free : ∀ x, d.place x ≠ to_) :
    (d.move r to_).Right := by
  intro x
  by_cases c : x = r
  · subst c; simp [Directory.byRecord, Directory.byPlace, Directory.move]
  · have apart : d.place x ≠ d.place r := by
      intro e
      have p := h x; have q := h r
      simp only [Directory.byRecord, e] at p
      simp only [Directory.byRecord] at q
      rw [p] at q
      exact c (by simpa using q)
    have := h x
    simp only [Directory.byRecord, Directory.byPlace, Directory.move, c, ite_false] at *
    rw [ite_eq_right (free x), ite_eq_right apart, this]

theorem names_by_place_do_not :
    let d : Directory := ⟨fun r => (1, r), fun i p => if i = 1 then some p else none⟩
    (d.byPlace (1, 7), (d.move 7 (2, 0)).byPlace (1, 7), (d.move 7 (2, 0)).byRecord 7) = (some 7, none, some 7) := by decide

end FerroLean.Bindings.Avalonia.Islands
