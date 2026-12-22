/-!
  # FerroLean.Bindings.Avalonia.WindowTable

  The design of one table for a window (`docs/avalonia-shim-architecture.md`, section 3.6). Each element of the tree is a row with a number. Columns in
  shared memory have its parent, its first child and the next one beside it, and 0 is nobody. FerroUI writes them, and .NET walks the tree by loads
  alone. No code has it yet.

  FerroUI has the list of the children of an element, so it knows the one before a place, and a change writes two links whatever the number of the
  children. The laws: after every sequence of changes a walk from the first child gives the list of FerroUI, and each child names its parent; a change
  must be written as a whole before anybody is told of it; and the name of a row that is free or has another element finds nobody.
-/

namespace FerroLean.Bindings.Avalonia.WindowTable

def put {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α := fun x => if x = k then v else f x

theorem put_same {α : Type} (f : Nat → α) (k : Nat) (v : α) : put f k v k = v := by simp [put]
theorem put_other {α : Type} (f : Nat → α) {k x : Nat} (v : α) (h : x ≠ k) : put f k v x = f x := by simp [put, h]

structure Table where
  parent : Nat → Nat := fun _ => 0
  first : Nat → Nat := fun _ => 0
  next : Nat → Nat := fun _ => 0

/-- A row comes behind `before`, or to the front. -/
def Table.link (t : Table) (p c : Nat) (before : Option Nat) : Table :=
  match before with
  | none => { parent := put t.parent c p, first := put t.first p c, next := put t.next c (t.first p) }
  | some l => { parent := put t.parent c p, first := t.first, next := put (put t.next c (t.next l)) l c }

/-- A row that is behind `before`, or at the front, goes. -/
def Table.unlink (t : Table) (p c : Nat) (before : Option Nat) : Table :=
  match before with
  | none => { parent := put t.parent c 0, first := put t.first p (t.next c), next := put t.next c 0 }
  | some l => { parent := put t.parent c 0, first := t.first, next := put (put t.next l (t.next c)) c 0 }

/-- .NET walks from a row over those beside it. -/
def walk (next : Nat → Nat) : Nat → Nat → List Nat
  | 0, _ => []
  | most + 1, r => if r = 0 then [] else r :: walk next most (next r)

/-- The lists of children FerroUI has, and the table. -/
structure State where
  kids : Nat → List Nat := fun _ => []
  table : Table := {}

inductive Step where
  /-- An element that is in no list comes to a place in the list of another. -/
  | insert (parent place child : Nat)
  /-- The one at a place goes. -/
  | remove (parent place : Nat)

/-- Whether a row is the child of nobody, as its element says by its parent. -/
def isFree (s : State) (c : Nat) : Bool := c != 0 && s.table.parent c == 0

def step (s : State) : Step → State
  | .insert p i c =>
    if p ≠ 0 ∧ isFree s c = true then
      { kids := put s.kids p ((s.kids p).take i ++ c :: (s.kids p).drop i), table := s.table.link p c ((s.kids p).take i).getLast? }
    else s
  | .remove p i => match (s.kids p).drop i with
    | [] => s
    | c :: rest => { kids := put s.kids p ((s.kids p).take i ++ rest), table := s.table.unlink p c ((s.kids p).take i).getLast? }

def run (steps : List Step) : State := steps.foldl step {}

/-- From `r` the links go over `rows` to `stop`. -/
def Chain (next : Nat → Nat) : Nat → List Nat → Nat → Prop
  | r, [], stop => r = stop
  | r, c :: rest, stop => r = c ∧ Chain next (next c) rest stop

theorem chain_of_two (next : Nat → Nat) (xs ys : List Nat) : ∀ r stop, Chain next r (xs ++ ys) stop ↔ ∃ m, Chain next r xs m ∧ Chain next m ys stop := by
  induction xs with
  | nil => exact fun r stop => ⟨fun h => ⟨r, rfl, h⟩, fun ⟨m, same, h⟩ => by cases same; exact h⟩
  | cons c rest ih =>
    intro r stop
    constructor
    · rintro ⟨is, h⟩
      obtain ⟨m, a, b⟩ := (ih _ _).1 h
      exact ⟨m, ⟨is, a⟩, b⟩
    · rintro ⟨m, ⟨is, a⟩, b⟩
      exact ⟨is, (ih _ _).2 ⟨m, a, b⟩⟩

theorem chain_of_others (next other : Nat → Nat) (xs : List Nat) (same : ∀ c ∈ xs, other c = next c) :
    ∀ r stop, Chain next r xs stop → Chain other r xs stop := by
  induction xs with
  | nil => exact fun _ _ h => h
  | cons c rest ih =>
    rintro r stop ⟨is, h⟩
    refine ⟨is, ?_⟩
    rw [same c List.mem_cons_self]
    exact ih (fun d hd => same d (List.mem_cons_of_mem _ hd)) _ _ h

theorem a_walk_gives_the_chain (next : Nat → Nat) (xs : List Nat) (some : ∀ c ∈ xs, c ≠ 0) :
    ∀ r most, Chain next r xs 0 → xs.length ≤ most → walk next most r = xs := by
  induction xs with
  | nil => intro r most h _; cases h; cases most <;> simp [walk]
  | cons c rest ih =>
    rintro r most ⟨is, h⟩ long
    subst is
    cases most with
    | zero => simp at long
    | succ most =>
      simp only [walk, ite_eq_right (some r List.mem_cons_self)]
      rw [ih (fun d hd => some d (List.mem_cons_of_mem _ hd)) _ most h (by simpa using long)]

/-- The table says what the lists say. -/
structure Same (s : State) : Prop where
  chains : ∀ p, p ≠ 0 → Chain s.table.next (s.table.first p) (s.kids p) 0
  parents : ∀ p c, c ∈ s.kids p → c ≠ 0 ∧ p ≠ 0 ∧ s.table.parent c = p
  once : ∀ p, (s.kids p).Nodup

theorem linked (s : State) (h : Same s) (p c : Nat) (xs ys : List Nat) (is : s.kids p = xs ++ ys) (hp : p ≠ 0) (hc : c ≠ 0) (free : s.table.parent c = 0) :
    Same { kids := put s.kids p (xs ++ c :: ys), table := s.table.link p c xs.getLast? } := by
  have nowhere : ∀ q, c ∉ s.kids q := fun q has => (h.parents q c has).2.1 ((h.parents q c has).2.2.symm.trans free)
  have once := h.once p
  have chain := h.chains p hp
  have away := nowhere p
  rw [is] at once chain away
  have parent : (s.table.link p c xs.getLast?).parent = put s.table.parent c p := by cases xs.getLast? <;> rfl
  refine ⟨fun q hq => ?_, fun q d hd => ?_, fun q => ?_⟩
  · by_cases same : q = p
    · subst same
      simp only [put_same]
      cases last : xs.getLast? with
      | none =>
        rw [List.getLast?_eq_none_iff] at last
        subst last
        simp only [Table.link, put_same, List.nil_append] at chain ⊢
        refine ⟨rfl, ?_⟩
        rw [put_same]
        exact chain_of_others _ _ ys (fun d hd => put_other _ _ (fun e => away (by simpa [e] using hd))) _ _ chain
      | some l =>
        obtain ⟨before, made⟩ := List.getLast?_eq_some_iff.1 last
        subst made
        simp only [List.append_assoc, List.singleton_append] at once chain away ⊢
        obtain ⟨m, a, at', b⟩ := (chain_of_two _ _ _ _ _).1 chain
        subst at'
        have apart := List.nodup_append.1 once
        have lc : c ≠ m := fun e => away (by simp [e])
        refine (chain_of_two _ _ _ _ _).2 ⟨m, chain_of_others _ _ before (fun d hd => ?_) _ _ a, rfl, ?_⟩
        · simp only [Table.link]
          rw [put_other _ _ (fun e => apart.2.2 d hd m List.mem_cons_self e), put_other _ _ (fun e => away (by simp [← e, hd]))]
        · simp only [Table.link, put_same]
          refine ⟨rfl, ?_⟩
          rw [put_other _ _ lc, put_same]
          refine chain_of_others _ _ ys (fun d hd => ?_) _ _ b
          rw [put_other _ _ (fun (e : d = m) => (List.nodup_cons.1 apart.2.1).1 (e ▸ hd)), put_other _ _ (fun e => away (by simp [← e, hd]))]
    · simp only [put_other _ _ same]
      refine chain_of_others s.table.next _ _ (fun d hd => ?_) _ _ ?_
      · have dc : d ≠ c := fun e => nowhere q (e ▸ hd)
        cases last : xs.getLast? with
        | none => simp only [Table.link]; exact put_other _ _ dc
        | some l =>
          have has : l ∈ s.kids p := by rw [is]; exact List.mem_append_left _ (List.mem_of_getLast? last)
          have dl : d ≠ l := fun e => same ((h.parents q d hd).2.2.symm.trans ((congrArg s.table.parent e).trans (h.parents p l has).2.2))
          simp only [Table.link]
          rw [put_other _ _ dl, put_other _ _ dc]
      · cases xs.getLast? with
        | none => simp only [Table.link]; rw [put_other _ _ same]; exact h.chains q hq
        | some l => exact h.chains q hq
  · simp only [parent]
    by_cases same : q = p
    · subst same
      simp only [put_same, List.mem_append, List.mem_cons] at hd
      by_cases dc : d = c
      · subst dc; exact ⟨hc, hp, put_same _ _ _⟩
      · have old : d ∈ s.kids q := by rw [is]; simp only [List.mem_append]; rcases hd with a | a | a; exact .inl a; exact absurd a dc; exact .inr a
        rw [put_other _ _ dc]; exact h.parents q d old
    · simp only [put_other _ _ same] at hd
      rw [put_other _ _ (fun (e : d = c) => nowhere q (e ▸ hd))]; exact h.parents q d hd
  · by_cases same : q = p
    · subst same
      simp only [put_same]
      have apart := List.nodup_append.1 once
      simp only [List.mem_append, not_or] at away
      refine List.nodup_append.2 ⟨apart.1, List.nodup_cons.2 ⟨away.2, apart.2.1⟩, fun a ha b hb => ?_⟩
      rcases List.mem_cons.1 hb with e | hb
      · subst e; exact fun e => away.1 (e ▸ ha)
      · exact apart.2.2 a ha b hb
    · simp only [put_other _ _ same]; exact h.once q

theorem unlinked (s : State) (h : Same s) (p c : Nat) (xs ys : List Nat) (is : s.kids p = xs ++ c :: ys) :
    Same { kids := put s.kids p (xs ++ ys), table := s.table.unlink p c xs.getLast? } := by
  have mine := h.parents p c (by rw [is]; simp)
  have once := h.once p
  have chain := h.chains p mine.2.1
  rw [is] at once chain
  have apart := List.nodup_append.1 once
  have parent : (s.table.unlink p c xs.getLast?).parent = put s.table.parent c 0 := by cases xs.getLast? <;> rfl
  have cx : ∀ d ∈ xs, d ≠ c := fun d hd => apart.2.2 d hd c List.mem_cons_self
  have cy : ∀ d ∈ ys, d ≠ c := fun d hd e => (List.nodup_cons.1 apart.2.1).1 (e ▸ hd)
  have others : ∀ q, q ≠ p → ∀ l ∈ s.kids p, ∀ d ∈ s.kids q, d ≠ l := fun q same l hl d hd e =>
    same ((h.parents q d hd).2.2.symm.trans ((congrArg s.table.parent e).trans (h.parents p l hl).2.2))
  refine ⟨fun q hq => ?_, fun q d hd => ?_, fun q => ?_⟩
  · by_cases same : q = p
    · subst same
      simp only [put_same]
      cases last : xs.getLast? with
      | none =>
        rw [List.getLast?_eq_none_iff] at last
        subst last
        simp only [Table.unlink, put_same, List.nil_append] at chain ⊢
        exact chain_of_others _ _ ys (fun d hd => put_other _ _ (cy d hd)) _ _ chain.2
      | some l =>
        obtain ⟨before, made⟩ := List.getLast?_eq_some_iff.1 last
        subst made
        simp only [List.append_assoc, List.singleton_append] at once chain ⊢
        obtain ⟨m, a, at', at'', b⟩ := (chain_of_two _ _ _ _ _).1 chain
        subst at'
        have parts := List.nodup_append.1 once
        refine (chain_of_two _ _ _ _ _).2 ⟨m, chain_of_others _ _ before (fun d hd => ?_) _ _ a, rfl, ?_⟩
        · simp only [Table.unlink]
          rw [put_other _ _ (cx d (by simp [hd])), put_other _ _ (fun e => parts.2.2 d hd m List.mem_cons_self e)]
        · simp only [Table.unlink]
          rw [put_other _ _ (cx m (by simp)), put_same]
          refine chain_of_others _ _ ys (fun d hd => ?_) _ _ b
          rw [put_other _ _ (cy d hd), put_other _ _ (fun (e : d = m) => (List.nodup_cons.1 parts.2.1).1 (e ▸ List.mem_cons_of_mem _ hd))]
    · simp only [put_other _ _ same]
      have dc := others q same c (by rw [is]; simp)
      cases last : xs.getLast? with
      | none =>
        simp only [Table.unlink]
        rw [put_other _ _ same]
        exact chain_of_others _ _ _ (fun d hd => put_other _ _ (dc d hd)) _ _ (h.chains q hq)
      | some l =>
        have dl := others q same l (by rw [is]; exact List.mem_append_left _ (List.mem_of_getLast? last))
        simp only [Table.unlink]
        exact chain_of_others _ _ _ (fun d hd => by rw [put_other _ _ (dc d hd), put_other _ _ (dl d hd)]) _ _ (h.chains q hq)
  · simp only [parent]
    by_cases same : q = p
    · subst same
      simp only [put_same, List.mem_append] at hd
      have old : d ∈ s.kids q := by rw [is]; simp only [List.mem_append, List.mem_cons]; exact hd.imp id .inr
      rw [put_other _ _ (hd.elim (cx d) (cy d))]; exact h.parents q d old
    · simp only [put_other _ _ same] at hd
      rw [put_other _ _ (others q same c (by rw [is]; simp) d hd)]; exact h.parents q d hd
  · by_cases same : q = p
    · subst same
      simp only [put_same]
      exact List.nodup_append.2 ⟨apart.1, (List.nodup_cons.1 apart.2.1).2, fun a ha b hb => apart.2.2 a ha b (List.mem_cons_of_mem _ hb)⟩
    · simp only [put_other _ _ same]; exact h.once q

end FerroLean.Bindings.Avalonia.WindowTable
