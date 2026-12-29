import FerroLean.Src.FerroUIBase.StyleTelling

/-!
  # FerroLean.Src.FerroUIBase.StyleEdges

  A look at all values as a step that is known beforehand (I10, I11 of the design): what it tells is a list made of the
  values before and of what the frames offer, the winners first (`StyleTelling.tells`), and then the properties that
  have no value any more, by number downwards. A step between two shared states may keep the list and send it to every
  element that has no local and no current value.
-/

namespace FerroLean.Src.FerroUIBase.StyleEdges
open FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore FerroLean.Src.FerroUIBase.StyleLooking
open FerroLean.Src.FerroUIBase.StyleTelling

variable {defaults : Nat → Int} {src : Sources}

/-- The properties that lose their value: they are told that they have the default. -/
def ends (defaults : Nat → Int) (src : Sources) (old : Nat → Int) (o : Offers) (ps : List Nat) : List Change :=
  ps.flatMap (fun p => if firstOf src p o = none ∧ old p ≠ defaults p then [⟨p, defaults p⟩] else [])

theorem the_end_of_a_value_is_told (old : Nat → Int) (o : Offers) (s : Store) (q : Nat) (h : Looked src s o)
    (high : ∀ p v k, firstOf src p o = some (v, k) → k < none_) (w : firstOf src q o = none → s.valueOf defaults q = old q) :
    (finish defaults s q).told = s.told ++ ends defaults src old o [q] := by
  have hq := h q
  simp only [ends, List.flatMap_cons, List.flatMap_nil, List.append_nil]
  unfold finish
  cases hf : firstOf src q o with
  | none =>
    rw [hf] at hq
    have was := w hf
    cases found : s.find q with
    | none =>
      have : old q = defaults q := by rw [← was]; simp [Store.valueOf, found]
      simp [this]
    | some v =>
      obtain ⟨a, b, c⟩ := hq v found
      have : v.value = old q := by rw [← was]; simp [Store.valueOf, found]
      by_cases e : old q = defaults q <;> simp [a, b, c, told_by_tell, this, e, Store.drop]
  | some r =>
    obtain ⟨v, k⟩ := r
    rw [hf] at hq
    obtain ⟨e, found, _, a, _, _⟩ := hq
    have no : (e.priority == none_) = false := by have := high q v k hf; simp only [beq_eq_false_iff_ne]; omega
    simp [found, no]

theorem finish_keeps_what_was_looked_at (o : Offers) (s : Store) (q : Nat) (h : Looked src s o)
    (high : ∀ p v k, firstOf src p o = some (v, k) → k < none_) :
    Looked src (finish defaults s q) o ∧ ∀ r, r ≠ q → (finish defaults s q).find r = s.find r := by
  have step : ∀ r, (finish defaults s q).find r = if r ∈ [q] ∧ firstOf src r o = none then none else s.find r := fun r =>
    finishing_drops_what_nobody_gave (defaults := defaults) [q] s o h high r
  refine ⟨fun r => ?_, fun r other => by rw [step]; simp [other]⟩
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

theorem the_ends_are_told_in_order (old : Nat → Int) (o : Offers) (ps : List Nat) (s : Store) (once : ps.Nodup) (h : Looked src s o)
    (high : ∀ p v k, firstOf src p o = some (v, k) → k < none_) (w : ∀ p, p ∈ ps → firstOf src p o = none → s.valueOf defaults p = old p) :
    (ps.foldl (finish defaults) s).told = s.told ++ ends defaults src old o ps := by
  induction ps generalizing s with
  | nil => simp [ends]
  | cons q rest ih =>
    obtain ⟨out, once⟩ := List.nodup_cons.mp once
    have kept := finish_keeps_what_was_looked_at (defaults := defaults) o s q h high
    rw [List.foldl_cons, ih _ once kept.1 (fun p hp hf => by
      rw [← w p (List.mem_cons_of_mem _ hp) hf]
      simp only [Store.valueOf, kept.2 p (by rintro rfl; exact out hp)]),
      the_end_of_a_value_is_told old o s q h high (w q (List.mem_cons_self ..))]
    simp [ends]

/-- The values of an element are kept by number. -/
def Ordered (l : List Effective) : Prop := l.Pairwise (fun a b => a.property < b.property)

theorem an_insert_keeps_the_order (v : Effective) (l : List Effective) (h : Ordered l) : Ordered (StyleStore.insert v l) := by
  have inside : ∀ (l : List Effective) (x : Effective), x ∈ StyleStore.insert v l → x = v ∨ x ∈ l := by
    intro l
    induction l with
    | nil => intro x hx; simpa [StyleStore.insert] using hx
    | cons y rest ih =>
      intro x hx
      unfold StyleStore.insert at hx
      split at hx
      · rcases List.mem_cons.mp hx with rfl | hx
        · simp
        · rcases ih x hx with a | a <;> simp [a]
      · split at hx <;> rcases List.mem_cons.mp hx with a | hx <;> simp_all
  induction l with
  | nil => simp [Ordered, StyleStore.insert]
  | cons y rest ih =>
    obtain ⟨first, more⟩ := List.pairwise_cons.mp h
    unfold StyleStore.insert
    split
    · rename_i less
      refine List.pairwise_cons.mpr ⟨fun x hx => ?_, ih more⟩
      rcases inside rest x hx with rfl | hx
      · exact less
      · exact first x hx
    · rename_i le
      split
      · rename_i same
        have same : y.property = v.property := by simpa using same
        exact List.pairwise_cons.mpr ⟨fun x hx => same ▸ first x hx, more⟩
      · rename_i other
        have other : y.property ≠ v.property := by simpa using other
        refine List.pairwise_cons.mpr ⟨fun x hx => ?_, h⟩
        rcases List.mem_cons.mp hx with rfl | hx
        · omega
        · have := first x hx; omega

theorem an_offer_keeps_the_order (l : Live) (s : Store) (x : Nat × Value) (h : Ordered s.values) : Ordered (offer defaults src none l s x).values := by
  unfold offer
  dsimp only
  split
  · exact h
  · split
    · unfold Store.tell
      split <;> exact an_insert_keeps_the_order _ _ h
    · exact h

/-- What a look at all tells: the winners that are another value than before, the strongest frame first, then what has no
    value any more, by number downwards. Elements with the same values before and the same frames are told the same. -/
theorem a_look_tells_its_step (s : Store) (clean : FromFrames s) (byNumber : Ordered s.values)
    (range : ∀ x, x ∈ offers s.frames → 1 ≤ priorityOf x.1.frame.rank ∧ priorityOf x.1.frame.rank < none_)
    (sorted : (offers s.frames).Pairwise (fun a b => priorityOf a.1.frame.rank ≤ priorityOf b.1.frame.rank)) :
    let o : Offers := (offers s.frames).map (fun x => ({ x.1 with seen := x.1.frame.on }, x.2))
    ∃ ps : List Nat, ps.Pairwise (· > ·) ∧
      (lookAll defaults src none s).told = s.told ++ tells src (s.valueOf defaults) [] o ++ ends defaults src (s.valueOf defaults) o ps := by
  intro o
  let seen : Live → Live := fun l => { l with seen := l.frame.on }
  let begun : Store := { s with values := s.values.map (begin_ false), frames := s.frames.map seen }
  have offered : offers begun.frames = o := by
    simp only [offers, begun, o, ← List.map_reverse, List.flatMap_map, List.map_flatMap]
    congr 1; funext l
    show (if l.frame.on = true then _ else _) = _
    cases l.frame.on <;> simp [seen]
  have begins : Looked src begun [] := by
    intro q
    simp only [firstOf, List.findSome?_nil]
    intro e found
    obtain ⟨v, hv, rfl⟩ := List.mem_map.mp (List.mem_of_find?_eq_some found)
    obtain ⟨a, b, c⟩ := clean v hv
    simp [open_, begin_, a, b, c]
  have waits : Waiting defaults src (s.valueOf defaults) begun [] := by
    intro p _
    have : begun.find p = (s.find p).map (begin_ false) := by
      simp only [Store.find, begun, List.find?_map]; rfl
    simp only [Store.valueOf, this]
    cases s.find p <;> rfl
  have folded : begun.frames.reverse.foldl (offerAll defaults src none) begun =
      (offers begun.frames).foldl (fun s x => offer defaults src none x.1 s x.2) begun := by
    simp only [offers, List.foldl_flatMap]
    congr 1; funext t l
    unfold offerAll
    cases l.frame.on <;> simp [List.foldl_map]
  have ranges : ∀ x, x ∈ o → 1 ≤ priorityOf x.1.frame.rank ∧ priorityOf x.1.frame.rank < none_ := by
    intro x hx; obtain ⟨y, hy, rfl⟩ := List.mem_map.mp hx; exact range y hy
  have sorts : ([] ++ o).Pairwise (fun (a b : Live × (Nat × Value)) => priorityOf a.1.frame.rank ≤ priorityOf b.1.frame.rank) := by
    simpa [o, List.pairwise_map] using sorted
  have looked := all_offers_are_looked_at (defaults := defaults) o begun [] begins ranges sorts
  have told := the_offers_tell_the_list (defaults := defaults) (s.valueOf defaults) o begun [] begins waits ranges sorts
  rw [offered] at folded
  rw [List.nil_append, ← folded] at looked
  rw [List.nil_append, ← folded] at told
  have high : ∀ q v k, firstOf src q o = some (v, k) → k < none_ := by
    intro q v k hf
    obtain ⟨y, hy, e⟩ := List.exists_of_findSome?_eq_some hf
    split at e
    · cases hg : given src y.2.2 with
      | none => rw [hg] at e; cases e
      | some u => rw [hg] at e; simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at e; rw [← e.2]; exact (ranges y hy).2
    · cases e
  have order : Ordered (begun.frames.reverse.foldl (offerAll defaults src none) begun).values := by
    rw [folded]
    have all : ∀ (l : Offers) (t : Store), Ordered t.values → Ordered (l.foldl (fun s x => offer defaults src none x.1 s x.2) t).values := by
      intro l
      induction l with
      | nil => intro t h; exact h
      | cons x rest ih => intro t h; exact ih _ (an_offer_keeps_the_order x.1 t x.2 h)
    exact all o begun (by simpa [Ordered, begun, List.pairwise_map, begin_] using byNumber)
  have whole : (lookAtValues defaults src none s).2 = (((begun.frames.reverse.foldl (offerAll defaults src none) begun).values.map (·.property)).reverse).foldl
      (finish defaults) (begun.frames.reverse.foldl (offerAll defaults src none) begun) := rfl
  rw [show (lookAll defaults src none s).told = (lookAtValues defaults src none s).2.told from rfl, whole]
  generalize begun.frames.reverse.foldl (offerAll defaults src none) begun = t at looked told order
  have down : (t.values.map (·.property)).reverse.Pairwise (· > ·) := by
    simpa [List.pairwise_reverse, List.pairwise_map, Ordered] using order
  refine ⟨(t.values.map (·.property)).reverse, down, ?_⟩
  rw [the_ends_are_told_in_order (s.valueOf defaults) o _ t (down.imp (fun h => Nat.ne_of_gt h)) looked high (fun p _ hf => told.2 p hf), told.1]

end FerroLean.Src.FerroUIBase.StyleEdges
