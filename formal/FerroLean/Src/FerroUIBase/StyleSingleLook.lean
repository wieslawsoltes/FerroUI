import FerroLean.Src.FerroUIBase.StyleLooking

/-!
  # FerroLean.Src.FerroUIBase.StyleSingleLook

  The look at one property (`reevaluate_effective_value`), for a property without a local and a current value: it gives
  the first value the frames offer, as a look at all does, and touches no other property. It may stop at the first frame
  that is weaker than what it found, for nothing behind it is stronger.
-/

namespace FerroLean.Src.FerroUIBase.StyleSingleLook
open FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore FerroLean.Src.FerroUIBase.StyleLooking

/-- What a frame has for a property. -/
def gives (src : Sources) (p : Nat) (l : Live) : Option Int := if l.frame.on then (l.frame.setters.find? (·.1 == p)).bind (fun x => given src x.2) else none
/-- The first that frames have, the strongest first. -/
def first (src : Sources) (p : Nat) (frames : List Live) : Option (Int × Int) :=
  frames.findSome? (fun l => (gives src p l).map (fun v => (v, priorityOf l.frame.rank)))

variable {defaults : Nat → Int} {src : Sources}

/-- The property has this value and priority, from a frame. -/
def Has (s : Store) (p : Nat) (v k : Int) : Prop := ∃ e, s.find p = some e ∧ e.value = v ∧ e.priority = k ∧ e.basePriority = k ∧ e.current = false

theorem taken (s : Store) (l : Live) (p : Nat) (g : Value) (v : Int) (has : given src g = some v) (nothing : ∀ e, s.find p = some e → open_ e)
    (low : 1 ≤ priorityOf l.frame.rank) (high : priorityOf l.frame.rank < none_) :
    Has (take defaults src none l s (p, g)) p v (priorityOf l.frame.rank) ∧ ∀ q, q ≠ p → (take defaults src none l s (p, g)).find q = s.find q := by
  simp only [none_] at high
  have yes : comesBefore (entryOf l p g) (priorityOf l.frame.rank) none (s.find p) = true := by
    cases found : s.find p with
    | none => rfl
    | some e =>
      obtain ⟨a, b, _⟩ := nothing e found
      simp only [none_] at a b
      simp only [comesBefore, a, b, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
      exact .inl (.inl ⟨high, high⟩)
  have start : ((s.find p).getD (fresh defaults p)).property = p ∧ ((s.find p).getD (fresh defaults p)).priority = 99 ∧ ((s.find p).getD (fresh defaults p)).basePriority = 99 := by
    cases found : s.find p with
    | none => exact ⟨rfl, rfl, rfl⟩
    | some e => obtain ⟨a, b, _⟩ := nothing e found; exact ⟨find_is_of_its_property s p e found, a, b⟩
  have same : ∀ q, (take defaults src none l s (p, g)).find q = (offer defaults src none l s (p, g)).find q := fun _ => rfl
  obtain ⟨prop, a, b⟩ := start
  have done : ∀ q, (offer defaults src none l s (p, g)).find q = if p = q then
      some { (s.find p).getD (fresh defaults p) with current := false, value := v, base := v, priority := priorityOf l.frame.rank, basePriority := priorityOf l.frame.rank, entry := some (entryOf l p g) }
      else s.find q := by
    intro q
    unfold offer
    simp only [has, yes, ite_true, find_tell, find_keep]
    generalize (s.find p).getD (fresh defaults p) = e at prop a b
    have put_ : put e (priorityOf l.frame.rank) v false = { e with current := false, value := v, base := v, priority := priorityOf l.frame.rank, basePriority := priorityOf l.frame.rank } := by
      simp only [put, a, b]
      rw [ite_eq_left (by omega), ite_eq_left (by omega)]
    simp only [put_, prop]
  refine ⟨⟨_, by rw [same, done, ite_eq_left rfl], rfl, rfl, rfl, rfl⟩, fun q other => by rw [same, done, ite_eq_right (Ne.symm other)]⟩

/-- A frame that is not stronger than what was found gives nothing. -/
theorem refused (s : Store) (l : Live) (p : Nat) (g : Value) (v k : Int) (has : Has s p v k) (order : k ≤ priorityOf l.frame.rank) :
    ∀ q, (take defaults src none l s (p, g)).find q = s.find q := by
  obtain ⟨e, found, _, pr, bp, cur⟩ := has
  have no : comesBefore (entryOf l p g) (priorityOf l.frame.rank) none (s.find p) = false := by
    simp only [comesBefore, found, pr, bp, cur, Bool.and_false, Bool.false_and, Bool.or_false, Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]
    omega
  intro q
  show (offer defaults src none l s (p, g)).find q = _
  unfold offer
  cases has : given src g <;> simp [has, no]

/-- No frame that has the property was turned since it was looked at, or it has no other setter: then the look stays one. -/
def Single (p : Nat) (l : Live) : Prop := (l.frame.setters.find? (·.1 == p)).isSome = true → l.frame.on = l.seen ∨ l.frame.setters.length ≤ 1

theorem nothing_more_after_the_first (p : Nat) (v k : Int) (frames : List Live) (s : Store) (has : Has s p v k)
    (order : ∀ l, l ∈ frames → k ≤ priorityOf l.frame.rank) (single : ∀ l, l ∈ frames → Single p l) :
    ∃ t, (askOne defaults src p none frames s).1 = some t ∧ ∀ q, t.find q = s.find q := by
  induction frames generalizing s with
  | nil => exact ⟨s, rfl, fun _ => rfl⟩
  | cons l rest ih =>
    have later := fun x hx => order x (List.mem_cons_of_mem _ hx)
    have singles := fun x hx => single x (List.mem_cons_of_mem _ hx)
    unfold askOne
    by_cases stop : isWeaker p l s = true
    · simp only [stop, ite_true]; exact ⟨s, rfl, fun _ => rfl⟩
    · simp only [stop, Bool.false_eq_true, ite_false]
      split
      · exact ih s has later singles
      · rename_i setter found
        have one : (l.frame.on != l.seen && decide (l.frame.setters.length > 1)) = false := by
          rcases single l (List.mem_cons_self ..) (by rw [found]; rfl) with a | a
          · simp [a]
          · simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]; right; omega
        have prop : setter.1 = p := by simpa using List.find?_some found
        simp only [one, Bool.false_eq_true, ite_false]
        obtain ⟨p', g⟩ := setter
        simp only at prop; subst prop
        have seen : ∀ q, (if (l.frame.on != l.seen) = true then s.see l else s).find q = s.find q := by intro q; split <;> rfl
        generalize (if (l.frame.on != l.seen) = true then s.see l else s) = u at seen
        have hasU : Has u p' v k := by obtain ⟨e, f, r⟩ := has; exact ⟨e, (seen p').trans f, r⟩
        split
        · have kept := refused (defaults := defaults) (src := src) u l p' g v k hasU (order l (List.mem_cons_self ..))
          have hasT : Has (take defaults src none l u (p', g)) p' v k := by obtain ⟨e, f, r⟩ := hasU; exact ⟨e, (kept p').trans f, r⟩
          obtain ⟨t, a, b⟩ := ih _ hasT later singles
          exact ⟨t, a, fun q => (b q).trans ((kept q).trans (seen q))⟩
        · obtain ⟨t, a, b⟩ := ih _ hasU later singles
          exact ⟨t, a, fun q => (b q).trans (seen q)⟩

theorem a_single_look_finds_the_first (p : Nat) (frames : List Live) (s : Store) (nothing : ∀ e, s.find p = some e → open_ e)
    (range : ∀ l, l ∈ frames → 1 ≤ priorityOf l.frame.rank ∧ priorityOf l.frame.rank < none_)
    (sorted : frames.Pairwise (fun a b => priorityOf a.frame.rank ≤ priorityOf b.frame.rank)) (single : ∀ l, l ∈ frames → Single p l) :
    ∃ t, (askOne defaults src p none frames s).1 = some t ∧ (∀ q, q ≠ p → t.find q = s.find q) ∧ match first src p frames with
      | some (v, k) => Has t p v k
      | none => t.find p = s.find p := by
  induction frames generalizing s with
  | nil => exact ⟨s, rfl, fun _ _ => rfl, rfl⟩
  | cons l rest ih =>
    obtain ⟨before, sorted⟩ := List.pairwise_cons.mp sorted
    have ranges := fun x hx => range x (List.mem_cons_of_mem _ hx)
    have singles := fun x hx => single x (List.mem_cons_of_mem _ hx)
    have r := range l (List.mem_cons_self ..)
    have strong : isWeaker p l s = false := by
      unfold isWeaker
      cases found : s.find p with
      | none => rfl
      | some e => obtain ⟨a, _, _⟩ := nothing e found; have := r.2; simp only [decide_eq_false_iff_not]; omega
    unfold askOne
    simp only [strong, Bool.false_eq_true, ite_false]
    cases found : l.frame.setters.find? (·.1 == p) with
    | none =>
      have none_ : gives src p l = none := by simp [gives, found]
      simp only [first, List.findSome?_cons, none_, Option.map_none]
      exact ih s nothing ranges sorted singles
    | some setter =>
      have one : (l.frame.on != l.seen && decide (l.frame.setters.length > 1)) = false := by
        rcases single l (List.mem_cons_self ..) (by rw [found]; rfl) with a | a
        · simp [a]
        · simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]; right; omega
      have prop : setter.1 = p := by simpa using List.find?_some found
      obtain ⟨p', g⟩ := setter
      simp only at prop; subst prop
      simp only [one, Bool.false_eq_true, ite_false]
      have seen : ∀ q, (if (l.frame.on != l.seen) = true then s.see l else s).find q = s.find q := by intro q; split <;> rfl
      generalize (if (l.frame.on != l.seen) = true then s.see l else s) = u at seen
      have nothingU : ∀ e, u.find p' = some e → open_ e := fun e h => nothing e ((seen p').symm.trans h)
      by_cases on : l.frame.on = true
      · simp only [on, ite_true]
        cases has : given src g with
        | some v =>
          have got : gives src p' l = some v := by simp [gives, on, found, has]
          obtain ⟨a, b⟩ := taken (defaults := defaults) u l p' g v has nothingU r.1 r.2
          obtain ⟨t, c, d⟩ := nothing_more_after_the_first (defaults := defaults) (src := src) p' v _ rest _ a before singles
          simp only [first, List.findSome?_cons, got, Option.map_some]
          refine ⟨t, c, fun q other => (d q).trans ((b q other).trans (seen q)), ?_⟩
          obtain ⟨e, f, x⟩ := a
          exact ⟨e, (d p').trans f, x⟩
        | none =>
          have none_ : gives src p' l = none := by simp [gives, on, found, has]
          have same : ∀ q, (take defaults src none l u (p', g)).find q = u.find q := by
            intro q; show (offer defaults src none l u (p', g)).find q = _; simp only [offer, has]
          obtain ⟨t, a, b, c⟩ := ih (take defaults src none l u (p', g)) (fun e h => nothingU e ((same p').symm.trans h)) ranges sorted singles
          simp only [first, List.findSome?_cons, none_, Option.map_none] at c ⊢
          refine ⟨t, a, fun q other => (b q other).trans ((same q).trans (seen q)), ?_⟩
          split at c
          · rename_i h; simp only [h]; exact c
          · rename_i h; simp only [h]; exact c.trans ((same p').trans (seen p'))
      · have none_ : gives src p' l = none := by simp [gives, on]
        simp only [on, Bool.false_eq_true, ite_false]
        obtain ⟨t, a, b, c⟩ := ih u nothingU ranges sorted singles
        simp only [first, List.findSome?_cons, none_, Option.map_none] at c ⊢
        refine ⟨t, a, fun q other => (b q other).trans (seen q), ?_⟩
        split at c
        · rename_i h; simp only [h]; exact c
        · rename_i h; simp only [h]; exact c.trans (seen p')

end FerroLean.Src.FerroUIBase.StyleSingleLook
