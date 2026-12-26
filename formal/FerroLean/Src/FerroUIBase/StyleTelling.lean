import FerroLean.Src.FerroUIBase.StyleLooking

/-!
  # FerroLean.Src.FerroUIBase.StyleTelling

  What a look tells, and in which order (I11 of the design): for the winners, the strongest frame first and its setters
  in order, each value that is another one than before. It is a function of the values before and of what the frames
  offer, so a step between two states can keep it as a list.
-/

namespace FerroLean.Src.FerroUIBase.StyleTelling
open FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore FerroLean.Src.FerroUIBase.StyleLooking

abbrev Offers := List (Live × (Nat × Value))

/-- The changes of a step: `old` are the values before, `done` the offers that were looked at already. -/
def tells (src : Sources) (old : Nat → Int) (done : Offers) : Offers → List Change
  | [] => []
  | x :: rest => (match given src x.2.2 with
      | some v => if (firstOf src x.2.1 done).isSome || old x.2.1 == v then [] else [⟨x.2.1, v⟩]
      | none => []) ++ tells src old (done ++ [x]) rest

variable {defaults : Nat → Int} {src : Sources}

/-- What has not been offered yet has the value it had. -/
def Waiting (defaults : Nat → Int) (src : Sources) (old : Nat → Int) (s : Store) (done : Offers) : Prop :=
  ∀ p, firstOf src p done = none → s.valueOf defaults p = old p

theorem told_by_tell (s : Store) (p : Nat) (a b : Int) : (s.tell p a b).told = s.told ++ if a == b then [] else [⟨p, b⟩] := by
  unfold Store.tell; split <;> simp_all

/-- One offer tells its value when it is the first for the property and another one than before. -/
theorem an_offer_tells_the_first (old : Nat → Int) (s : Store) (done : Offers) (x : Live × (Nat × Value)) (h : Looked src s done)
    (w : Waiting defaults src old s done) (high : priorityOf x.1.frame.rank < none_) (low : 1 ≤ priorityOf x.1.frame.rank)
    (later : ∀ p v k, firstOf src p done = some (v, k) → k ≤ priorityOf x.1.frame.rank) :
    (offer defaults src none x.1 s x.2).told = s.told ++ tells src old done [x] ∧
    Waiting defaults src old (offer defaults src none x.1 s x.2) (done ++ [x]) := by
  obtain ⟨l, q, g⟩ := x
  simp only [none_] at high low later
  have hq := h q
  unfold offer
  cases hg : given src g with
  | none =>
    simp only [hg]
    refine ⟨by simp [tells, hg], fun p hp => w p ?_⟩
    rw [first_of_more] at hp
    cases hf : firstOf src p done with
    | none => rfl
    | some r => rw [hf] at hp; cases hp
  | some v =>
    cases hfq : firstOf src q done with
    | some r =>
      obtain ⟨v0, k0⟩ := r
      have order := later q v0 k0 hfq
      rw [hfq] at hq
      obtain ⟨e, found, _, pr, bp, cur⟩ := hq
      have no : comesBefore (entryOf l q g) (priorityOf l.frame.rank) none (s.find q) = false := by
        simp only [comesBefore, found, pr, bp, cur, Bool.and_false, Bool.false_and, Bool.or_false, Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]
        omega
      simp only [hg, no, Bool.false_eq_true, ite_false]
      refine ⟨by simp [tells, hg, hfq], fun p hp => w p ?_⟩
      rw [first_of_more] at hp
      cases hf : firstOf src p done with
      | none => rfl
      | some r => rw [hf] at hp; cases hp
    | none =>
      rw [hfq] at hq
      have was := w q hfq
      have yes : comesBefore (entryOf l q g) (priorityOf l.frame.rank) none (s.find q) = true := by
        cases found : s.find q with
        | none => rfl
        | some e =>
          obtain ⟨a, b, _⟩ := hq e found
          simp only [none_] at a b
          simp only [comesBefore, a, b, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
          exact .inl (.inl ⟨high, high⟩)
      have start : ((s.find q).getD (fresh defaults q)).property = q ∧ ((s.find q).getD (fresh defaults q)).priority = 99 ∧
          ((s.find q).getD (fresh defaults q)).basePriority = 99 ∧ ((s.find q).getD (fresh defaults q)).value = old q := by
        rw [← was]
        cases found : s.find q with
        | none => simp [fresh, none_, Store.valueOf, found]
        | some e =>
          obtain ⟨a, b, _⟩ := hq e found
          exact ⟨find_is_of_its_property s q e found, a, b, by simp [Store.valueOf, found]⟩
      obtain ⟨prop, a, b, val⟩ := start
      simp only [hg, yes, ite_true]
      generalize (s.find q).getD (fresh defaults q) = e at prop a b val
      have put_ : put e (priorityOf l.frame.rank) v false = { e with current := false, value := v, base := v, priority := priorityOf l.frame.rank, basePriority := priorityOf l.frame.rank } := by
        simp only [put, a, b]
        rw [ite_eq_left (by omega), ite_eq_left (by omega)]
      have value : (put e (priorityOf l.frame.rank) v false).value = v := by rw [put_]
      have property : (put e (priorityOf l.frame.rank) v false).property = q := by rw [put_]; exact prop
      refine ⟨by simp [told_by_tell, value, val, tells, hg, hfq, Store.keep], fun p hp => ?_⟩
      rw [first_of_more] at hp
      have other : q ≠ p := by rintro rfl; rw [hfq] at hp; simp [hg] at hp
      have before : firstOf src p done = none := by
        cases hf : firstOf src p done with
        | none => rfl
        | some r => rw [hf] at hp; cases hp
      rw [← w p before]
      simp [Store.valueOf, find_tell, find_keep, property, other]

/-- All offers of a look, one after the other, tell the list. -/
theorem the_offers_tell_the_list (old : Nat → Int) (o : Offers) (s : Store) (done : Offers) (h : Looked src s done) (w : Waiting defaults src old s done)
    (range : ∀ x, x ∈ o → 1 ≤ priorityOf x.1.frame.rank ∧ priorityOf x.1.frame.rank < none_)
    (sorted : (done ++ o).Pairwise (fun a b => priorityOf a.1.frame.rank ≤ priorityOf b.1.frame.rank)) :
    (o.foldl (fun s x => offer defaults src none x.1 s x.2) s).told = s.told ++ tells src old done o ∧
    Waiting defaults src old (o.foldl (fun s x => offer defaults src none x.1 s x.2) s) (done ++ o) := by
  induction o generalizing s done with
  | nil => simpa [tells] using w
  | cons x rest ih =>
    have first : ∀ p v k, firstOf src p done = some (v, k) → k ≤ priorityOf x.1.frame.rank := by
      intro p v k hf
      obtain ⟨y, hy, e⟩ := List.exists_of_findSome?_eq_some hf
      split at e
      · cases hg : given src y.2.2 with
        | none => rw [hg] at e; cases e
        | some u =>
          rw [hg] at e
          simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at e
          rw [← e.2]
          exact (List.pairwise_append.mp sorted).2.2 y hy x (List.mem_cons_self ..)
      · cases e
    have r := range x (List.mem_cons_self ..)
    have one := an_offer_tells_the_first (defaults := defaults) old s done x h w r.2 r.1 first
    have more := ih (offer defaults src none x.1 s x.2) (done ++ [x]) (an_offer_is_taken_once s done x h r.1 r.2 first) one.2
      (fun y hy => range y (List.mem_cons_of_mem _ hy)) (by simpa using sorted)
    refine ⟨?_, by simpa using more.2⟩
    rw [List.foldl_cons, more.1, one.1, List.append_assoc]
    simp [tells]

/-- What the list says does not depend on how the values came to be: equal values before, equal offers, equal telling. -/
theorem a_step_is_a_function_of_its_ends (one two : Nat → Int) (same : ∀ p, one p = two p) (done o : Offers) : tells src one done o = tells src two done o := by
  rw [funext same]

/-- A step to the state one is in tells nothing: after a look at all, the looks of the other rules that turned are idle. -/
theorem a_second_look_tells_nothing (old : Nat → Int) (o done : Offers)
    (there : ∀ p v k, firstOf src p (done ++ o) = some (v, k) → old p = v) : tells src old done o = [] := by
  induction o generalizing done with
  | nil => rfl
  | cons x rest ih =>
    simp only [tells, List.append_eq_nil_iff]
    refine ⟨?_, ih (done ++ [x]) (by simpa using there)⟩
    cases hg : given src x.2.2 with
    | none => rfl
    | some v =>
      cases hf : firstOf src x.2.1 done with
      | some r => simp
      | none =>
        have : firstOf src x.2.1 (done ++ x :: rest) = some (v, priorityOf x.1.frame.rank) := by
          have one := first_of_more (src := src) x.2.1 done x
          rw [hf] at one
          simp only [ite_true, hg, Option.map_some] at one
          rw [show done ++ x :: rest = (done ++ [x]) ++ rest by simp]
          simp only [firstOf, List.findSome?_append] at one ⊢
          rw [one]; rfl
        simp [there _ _ _ this]

end FerroLean.Src.FerroUIBase.StyleTelling
