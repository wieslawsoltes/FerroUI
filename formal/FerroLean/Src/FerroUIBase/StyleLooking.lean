import FerroLean.Src.FerroUIBase.StyleStore

/-!
  # FerroLean.Src.FerroUIBase.StyleLooking

  What a look at all values comes to when no value is a local or a current one: every property has the first value the
  frames offer, from the strongest down, and nothing of what it had before is left. So two ways to the same frames end
  in the same values, which is why a step from one interned state to another may be applied without looking (I10).
-/

namespace FerroLean.Src.FerroUIBase.StyleLooking
open FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore

/-- What the frames offer, the strongest first. -/
def offers (frames : List Live) : List (Live × (Nat × Value)) :=
  frames.reverse.flatMap (fun l => if l.frame.on then l.frame.setters.map (fun x => (l, x)) else [])

/-- The first value that is offered for a property, with its priority. -/
def firstOf (src : Sources) (p : Nat) (o : List (Live × (Nat × Value))) : Option (Int × Int) :=
  o.findSome? (fun x => if x.2.1 = p then (given src x.2.2).map (fun v => (v, priorityOf x.1.frame.rank)) else none)

variable {defaults : Nat → Int} {src : Sources}

theorem find_insert (v : Effective) (l : List Effective) (p : Nat) :
    (StyleStore.insert v l).find? (·.property == p) = if v.property = p then some v else l.find? (·.property == p) := by
  induction l with
  | nil => by_cases c : v.property = p <;> simp [StyleStore.insert, c]
  | cons x rest ih =>
    unfold StyleStore.insert
    split
    · rename_i less
      by_cases c : x.property = p
      · have : v.property ≠ p := by omega
        simp [c, this]
      · simp only [List.find?_cons, show (x.property == p) = false by simpa using c, ih]
    · split
      · rename_i same
        have same : x.property = v.property := by simpa using same
        by_cases c : v.property = p
        · simp [c]
        · simp [same, c]
      · by_cases c : v.property = p <;> simp [c]

theorem find_keep (s : Store) (v : Effective) (p : Nat) : (s.keep v).find p = if v.property = p then some v else s.find p :=
  find_insert v s.values p
theorem find_tell (s : Store) (q : Nat) (a b : Int) (p : Nat) : (s.tell q a b).find p = s.find p := by
  unfold Store.tell; split <;> rfl
theorem find_drop (s : Store) (q p : Nat) : (s.drop q).find p = if q = p then none else s.find p := by
  simp only [Store.drop, Store.find, List.find?_filter]
  by_cases c : q = p
  · subst c; simp only [ite_true, List.find?_eq_none]; intro x _; simp
  · simp only [c, ite_false]
    congr 1; funext x
    by_cases d : x.property = p
    · simp [d, Ne.symm c]
    · simp [d]
theorem find_is_of_its_property (s : Store) (p : Nat) (v : Effective) (h : s.find p = some v) : v.property = p := by
  simpa using List.find?_some h

/-- Nothing has given a value yet. -/
def open_ (v : Effective) : Prop := v.priority = none_ ∧ v.basePriority = none_ ∧ v.current = false

/-- Where a look is after some offers. -/
def Looked (src : Sources) (s : Store) (done : List (Live × (Nat × Value))) : Prop := ∀ p, match firstOf src p done with
  | some (v, k) => ∃ e, s.find p = some e ∧ e.value = v ∧ e.priority = k ∧ e.basePriority = k ∧ e.current = false
  | none => ∀ e, s.find p = some e → open_ e

theorem first_of_more (p : Nat) (done : List (Live × (Nat × Value))) (x : Live × (Nat × Value)) :
    firstOf src p (done ++ [x]) = match firstOf src p done with
      | some r => some r
      | none => if x.2.1 = p then (given src x.2.2).map (fun v => (v, priorityOf x.1.frame.rank)) else none := by
  simp only [firstOf, List.findSome?_append]
  cases List.findSome? _ done <;> simp [Option.or]

theorem an_offer_is_taken_once (s : Store) (done : List (Live × (Nat × Value))) (x : Live × (Nat × Value)) (h : Looked src s done)
    (low : 1 ≤ priorityOf x.1.frame.rank) (high : priorityOf x.1.frame.rank < none_)
    (later : ∀ p v k, firstOf src p done = some (v, k) → k ≤ priorityOf x.1.frame.rank) :
    Looked src (offer defaults src none x.1 s x.2) (done ++ [x]) := by
  obtain ⟨l, q, g⟩ := x
  intro p
  rw [first_of_more]
  have hp := h p
  have hq := h q
  simp only [none_] at *
  unfold offer
  cases hg : given src g with
  | none => simp only [hg, Option.map_none]; cases hf : firstOf src p done with
    | some r => rw [hf] at hp; exact hp
    | none => rw [hf] at hp; simpa using hp
  | some v =>
    simp only [hg, Option.map_some]
    cases hfq : firstOf src q done with
    | some r =>
      obtain ⟨v0, k0⟩ := r
      have order := later q v0 k0 hfq
      rw [hfq] at hq
      obtain ⟨e, found, _, pr, bp, cur⟩ := hq
      have no : comesBefore (entryOf l q g) (priorityOf l.frame.rank) none (s.find q) = false := by
        simp only [comesBefore, found, pr, bp, cur, Bool.and_false, Bool.false_and, Bool.or_false, Bool.or_eq_false_iff, Bool.and_eq_false_iff, decide_eq_false_iff_not]
        omega
      simp only [no, Bool.false_eq_true, ite_false]
      cases hf : firstOf src p done with
      | some r => rw [hf] at hp; exact hp
      | none =>
        have : q ≠ p := by rintro rfl; rw [hf] at hfq; cases hfq
        rw [hf] at hp; simpa [this] using hp
    | none =>
      rw [hfq] at hq
      have yes : comesBefore (entryOf l q g) (priorityOf l.frame.rank) none (s.find q) = true := by
        cases found : s.find q with
        | none => rfl
        | some e =>
          obtain ⟨a, b, _⟩ := hq e found
          simp only [none_] at a b
          simp only [comesBefore, a, b, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq]
          exact .inl (.inl ⟨high, high⟩)
      simp only [yes, ite_true, find_tell, find_keep]
      have start : ∀ e, (s.find q).getD (fresh defaults q) = e → e.property = q ∧ e.priority = 99 ∧ e.basePriority = 99 := by
        intro e he
        cases found : s.find q with
        | none => rw [found] at he; simp only [Option.getD_none] at he; subst he; exact ⟨rfl, rfl, rfl⟩
        | some x =>
          rw [found] at he; simp only [Option.getD_some] at he; subst he
          obtain ⟨a, b, _⟩ := hq x found
          exact ⟨find_is_of_its_property s q x found, a, b⟩
      obtain ⟨prop, a, b⟩ := start _ rfl
      generalize (s.find q).getD (fresh defaults q) = e at prop a b
      have put_ : put e (priorityOf l.frame.rank) v false = { e with current := false, value := v, base := v, priority := priorityOf l.frame.rank, basePriority := priorityOf l.frame.rank } := by
        simp only [put, a, b]
        rw [ite_eq_left (by omega), ite_eq_left (by omega)]
      simp only [put_, prop]
      by_cases c : q = p
      · subst c; rw [hfq]; simp only [ite_true]; exact ⟨_, rfl, rfl, rfl, rfl, rfl⟩
      · simp only [c, ite_false]
        cases hf : firstOf src p done with
        | some r => rw [hf] at hp; exact hp
        | none => rw [hf] at hp; exact hp

theorem all_offers_are_looked_at (o : List (Live × (Nat × Value))) (s : Store) (done : List (Live × (Nat × Value))) (h : Looked src s done)
    (range : ∀ x, x ∈ o → 1 ≤ priorityOf x.1.frame.rank ∧ priorityOf x.1.frame.rank < none_)
    (sorted : (done ++ o).Pairwise (fun a b => priorityOf a.1.frame.rank ≤ priorityOf b.1.frame.rank)) :
    Looked src (o.foldl (fun s x => offer defaults src none x.1 s x.2) s) (done ++ o) := by
  induction o generalizing s done with
  | nil => simpa using h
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
    have := ih (offer defaults src none x.1 s x.2) (done ++ [x]) (an_offer_is_taken_once s done x h r.1 r.2 first)
      (fun y hy => range y (List.mem_cons_of_mem _ hy)) (by simpa using sorted)
    simpa using this

theorem finish_is_for_its_property (s : Store) (q p : Nat) : (finish defaults s q).find p = if q = p then
      (match s.find q with
      | some v => if v.priority == none_ && !v.current && v.basePriority == none_ then none else (finish defaults s q).find p
      | none => s.find p)
    else s.find p := by
  unfold finish
  cases found : s.find q with
  | none => by_cases c : q = p <;> simp [c]
  | some v =>
    have own := find_is_of_its_property s q v found
    by_cases c : q = p
    · subst c
      simp only [ite_true]
      cases h1 : (v.priority == none_ && !v.current) <;> cases h2 : (v.basePriority == none_) <;> simp [find_tell, find_drop]
    · simp only [c, ite_false]
      split
      · split
        · simp [find_tell, find_drop, c]
        · have : (put v v.basePriority v.base false).property = v.property := by unfold put; dsimp only; split <;> split <;> rfl
          simp [find_tell, find_keep, this, own, c]
      · rfl

/-- After the look what was offered is there, and what was not is gone. -/
theorem finishing_drops_what_nobody_gave (ps : List Nat) (s : Store) (o : List (Live × (Nat × Value))) (h : Looked src s o)
    (range : ∀ p v k, firstOf src p o = some (v, k) → k < none_) (p : Nat) :
    (ps.foldl (finish defaults) s).find p = if p ∈ ps ∧ firstOf src p o = none then none else s.find p := by
  induction ps generalizing s with
  | nil => simp
  | cons q rest ih =>
    have step : ∀ r, (finish defaults s q).find r = if q = r ∧ firstOf src r o = none then none else s.find r := by
      intro r
      rw [finish_is_for_its_property]
      by_cases c : q = r
      · subst c
        have hq := h q
        cases hf : firstOf src q o with
        | none =>
          rw [hf] at hq
          cases found : s.find q with
          | none => simp
          | some v => obtain ⟨a, b, d⟩ := hq v found; simp [a, b, d]
        | some x =>
          obtain ⟨v, k⟩ := x
          rw [hf] at hq
          obtain ⟨e, found, _, a, _, d⟩ := hq
          have := range q v k hf
          have no : (e.priority == none_) = false := by simp only [beq_eq_false_iff_ne]; omega
          simp [found, no, finish, d]
      · simp [c]
    have next : Looked src (finish defaults s q) o := by
      intro r
      have hr := h r
      cases hf : firstOf src r o with
      | none =>
        rw [hf] at hr
        intro e he
        rw [step r] at he
        split at he
        · cases he
        · exact hr e he
      | some x => rw [hf] at hr; simpa [step r, hf] using hr
    simp only [List.foldl_cons, ih _ next, step]
    by_cases c : firstOf src p o = none
    · by_cases d : q = p
      · subst d; by_cases e : q ∈ rest <;> simp [c, e]
      · by_cases e : p ∈ rest <;> simp [c, d, e, Ne.symm d]
    · simp [c]

/-- A value that a frame gave, and no local or current one. -/
def FromFrames (s : Store) : Prop := ∀ v, v ∈ s.values → v.current = false ∧ v.priority ≠ 0 ∧ v.basePriority ≠ 0

/-- The value of every property after a look is the first that is offered, else there is none: whatever was there before.
    `offers` is taken of the frames as they are now, in their order. -/
theorem a_look_gives_the_first_offer (s : Store) (clean : FromFrames s)
    (range : ∀ x, x ∈ offers s.frames → 1 ≤ priorityOf x.1.frame.rank ∧ priorityOf x.1.frame.rank < none_)
    (sorted : (offers s.frames).Pairwise (fun a b => priorityOf a.1.frame.rank ≤ priorityOf b.1.frame.rank)) (p : Nat) :
    (lookAll defaults src none s).valueOf defaults p = ((firstOf src p (offers s.frames)).map (·.1)).getD (defaults p) ∧
    (lookAll defaults src none s).priorityOf p = ((firstOf src p (offers s.frames)).map (·.2)).getD none_ := by
  let seen : Live → Live := fun l => { l with seen := l.frame.on }
  let begun : Store := { s with values := s.values.map (begin_ false), frames := s.frames.map seen }
  have same : ∀ l : List (Live × (Nat × Value)), firstOf src p (l.map (fun x => (seen x.1, x.2))) = firstOf src p l := by
    intro l; simp only [firstOf, List.findSome?_map]; rfl
  have offered : offers begun.frames = (offers s.frames).map (fun x => (seen x.1, x.2)) := by
    simp only [offers, begun, ← List.map_reverse, List.flatMap_map, List.map_flatMap]
    congr 1; funext l
    show (if l.frame.on = true then _ else _) = _
    cases l.frame.on <;> simp [seen]
  have begins : Looked src begun [] := by
    intro q; simp only [firstOf, List.findSome?_nil]; intro e found
    have inside := List.mem_of_find?_eq_some found
    obtain ⟨v, hv, rfl⟩ := List.mem_map.mp inside
    obtain ⟨a, b, c⟩ := clean v hv
    simp [open_, begin_, a, b, c]
  have folded : begun.frames.reverse.foldl (offerAll defaults src none) begun =
      (offers begun.frames).foldl (fun s x => offer defaults src none x.1 s x.2) begun := by
    simp only [offers, List.foldl_flatMap]
    congr 1; funext t l
    unfold offerAll
    cases l.frame.on <;> simp [List.foldl_map]
  have looked := all_offers_are_looked_at (defaults := defaults) (offers begun.frames) begun [] begins
    (by rw [offered]; intro x hx; obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hx; exact range y hy)
    (by rw [offered]; simpa [List.pairwise_map, seen] using sorted)
  rw [List.nil_append, ← folded] at looked
  have high : ∀ q v k, firstOf src q (offers begun.frames) = some (v, k) → k < none_ := by
    intro q v k hf
    obtain ⟨y, hy, e⟩ := List.exists_of_findSome?_eq_some hf
    rw [offered] at hy
    obtain ⟨z, hz, rfl⟩ := List.mem_map.mp hy
    split at e
    · cases hg : given src z.2.2 with
      | none => rw [hg] at e; cases e
      | some u => rw [hg] at e; simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at e; rw [← e.2]; exact (range z hz).2
    · cases e
  have whole : (lookAtValues defaults src none s).2 = (((begun.frames.reverse.foldl (offerAll defaults src none) begun).values.map (·.property)).reverse).foldl
      (finish defaults) (begun.frames.reverse.foldl (offerAll defaults src none) begun) := rfl
  change (lookAtValues defaults src none s).2.valueOf defaults p = _ ∧ (lookAtValues defaults src none s).2.priorityOf p = _
  rw [whole]
  generalize begun.frames.reverse.foldl (offerAll defaults src none) begun = t at looked
  have ends := finishing_drops_what_nobody_gave (defaults := defaults) (t.values.map (·.property)).reverse t _ looked high p
  have here := looked p
  simp only [Store.valueOf, Store.priorityOf, ends]
  rw [offered, same] at here ⊢
  cases hf : firstOf src p (offers s.frames) with
  | some r =>
    obtain ⟨v, k⟩ := r
    rw [hf] at here
    obtain ⟨e, found, a, b, _⟩ := here
    simp [found, a, b]
  | none =>
    cases found : t.find p with
    | none => simp
    | some e =>
      have : p ∈ (t.values.map (·.property)).reverse := by
        rw [List.mem_reverse, List.mem_map]; exact ⟨e, List.mem_of_find?_eq_some found, find_is_of_its_property _ p e found⟩
      rw [ite_eq_left ⟨this, rfl⟩]; simp

end FerroLean.Src.FerroUIBase.StyleLooking
