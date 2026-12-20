import FerroLean.Src.FerroUIBase.StyleSets

/-!
  # FerroLean.Src.FerroUIBase.StyleLists

  The rules of an element come from several lists: those of its hosts, the outermost first. Each list may be compiled by
  itself, and the sets joined (`union`): so a list that changes or goes takes only its own sets with it.
-/

namespace FerroLean.Src.FerroUIBase.StyleLists
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleCompiled
open FerroLean.Src.FerroUIBase.StyleSets

/-- No `^` outside of a style: nothing is there that it could mean. -/
def bare : Side → Option Rule := fun _ => some .never

/-- What is remembered for a list: the version it was made from, the facts, whether the element is the host. -/
structure Known where
  list : Nat
  version : Nat
  facts : Facts
  isHost : Bool
  set : List Entry

/-- What is remembered was made from the list as it is in the version that is named. -/
def Right (w : World) (lists : Nat → Nat → Doc) (k : Known) : Prop := setOf w k.facts k.isHost bare (lists k.list k.version) = some k.set

/-- The sets of the hosts, joined one after the other, are the hits of the element: each list needs only its own key. -/
theorem lists_are_compiled_one_by_one (w : World) (f : Facts) (at_ : Side → Nat) (d : Describes w f at_) (stylesOf : Nat → Doc)
    (hosts : List Nat) (sets : Nat → List Entry)
    (made : ∀ h, h ∈ hosts → setOf w f (some h == some (at_ .own)) bare (stylesOf h) = some (sets h)) :
    hosts.flatMap (fun h => hits w (some h) (at_ .own) outside (stylesOf h)) =
      (hosts.flatMap sets).flatMap (Entry.hit (fun s => (w.get (at_ s)).classes)) := by
  induction hosts with
  | nil => rfl
  | cons h rest ih =>
    simp only [List.flatMap_cons, List.flatMap_append]
    rw [ih (fun x hx => made x (List.mem_cons_of_mem _ hx)),
      a_set_is_what_the_element_gets w f at_ d (some h) outside (fun _ => rfl) bare
        (fun side r hr => by simp only [bare, Option.some.injEq] at hr; subst hr; rfl) (stylesOf h) (sets h) (made h (List.mem_cons_self ..))]

/-- A list changes: what is remembered of the others is still right, so nothing else has to go. -/
theorem a_change_of_a_list_leaves_the_others (w : World) (before after : Nat → Nat → Doc) (known : List Known) (changed : Nat)
    (right : ∀ k, k ∈ known → Right w before k) (others : ∀ l v, l ≠ changed → after l v = before l v) :
    ∀ k, k ∈ known.filter (fun k => k.list != changed) → Right w after k := by
  intro k hk
  obtain ⟨hk, other⟩ := List.mem_filter.mp hk
  have other : k.list ≠ changed := by simpa using other
  unfold Right
  rw [others _ _ other]
  exact right k hk

/-- With versions in the key not even the sets of the list that changed are wrong: they are only not asked for again. -/
theorem a_version_is_never_wrong (w : World) (before after : Nat → Nat → Doc) (k : Known) (right : Right w before k)
    (kept : after k.list k.version = before k.list k.version) : Right w after k := by
  unfold Right; rw [kept]; exact right

/-! ## Joining

`add` puts a rule behind all that are weaker or equal, which is a stable sort by rank of the rules in the order they came. -/

/-- From the weakest to the strongest. -/
def Sorted (l : List Frame) : Prop := l.Pairwise (fun a b => b.rank ≤ a.rank)

theorem add_keeps_the_order (f : Frame) (l : List Frame) (h : Sorted l) : Sorted (add f l) := by
  induction l with
  | nil => simp [add, Sorted]
  | cons g rest ih =>
    obtain ⟨first, more⟩ := List.pairwise_cons.mp h
    unfold add
    split
    · rename_i le
      refine List.pairwise_cons.mpr ⟨fun x hx => ?_, ih more⟩
      rcases (add_has f x rest).mp hx with rfl | hx
      · exact le
      · exact first x hx
    · rename_i gt
      refine List.pairwise_cons.mpr ⟨fun x hx => ?_, h⟩
      rcases List.mem_cons.mp hx with rfl | hx
      · omega
      · have := first x hx; omega

theorem ordered_is_sorted (l : List Frame) : Sorted (ordered l) := by
  have all : ∀ (l acc : List Frame), Sorted acc → Sorted (l.foldl (fun l f => add f l) acc) := by
    intro l
    induction l with
    | nil => intro acc h; exact h
    | cons f rest ih => intro acc h; exact ih _ (add_keeps_the_order f acc h)
  exact all l [] (by simp [Sorted])

theorem add_to_the_end (f : Frame) (l : List Frame) (h : ∀ g, g ∈ l → f.rank ≤ g.rank) : add f l = l ++ [f] := by
  induction l with
  | nil => rfl
  | cons g rest ih =>
    simp only [add, h g (List.mem_cons_self ..), ite_true, List.cons_append]
    rw [ih (fun x hx => h x (List.mem_cons_of_mem _ hx))]

theorem what_is_sorted_stays (l : List Frame) (h : Sorted l) : ordered l = l := by
  have all : ∀ (l acc : List Frame), Sorted (acc ++ l) → l.foldl (fun l f => add f l) acc = acc ++ l := by
    intro l
    induction l with
    | nil => intro acc _; simp
    | cons f rest ih =>
      intro acc h
      rw [List.foldl_cons, add_to_the_end f acc (fun g hg => (List.pairwise_append.mp h).2.2 g hg f (List.mem_cons_self ..)), ih _ (by simpa using h)]
      simp
  simpa [ordered] using all l [] (by simpa using h)

/-- The sets of some lists may be joined, and the next one to what came out: it is as if all came one after the other. -/
theorem sets_are_joined_step_by_step (one two : List Frame) : ordered (ordered one ++ two) = ordered (one ++ two) := by
  have step : ∀ a b : List Frame, ordered (a ++ b) = b.foldl (fun l f => add f l) (ordered a) := by intro a b; simp [ordered]
  rw [step, step, what_is_sorted_stays _ (ordered_is_sorted one)]

theorem add_commutes (f g : Frame) (l : List Frame) (other : f.rank ≠ g.rank) : add f (add g l) = add g (add f l) := by
  induction l with
  | nil =>
    by_cases h : f.rank ≤ g.rank
    · have : ¬ g.rank ≤ f.rank := by omega
      simp [add, h, this]
    · have : g.rank ≤ f.rank := by omega
      simp [add, h, this]
  | cons x rest ih =>
    by_cases a : f.rank ≤ x.rank <;> by_cases b : g.rank ≤ x.rank <;> by_cases c : f.rank ≤ g.rank <;> by_cases d : g.rank ≤ f.rank <;>
      first | omega | simp [add, a, b, c, d, ih]

/-- Rules of another kind have another rank, so a theme may be joined before the styles or after them. -/
theorem kinds_may_be_joined_in_any_order (one two : List Frame) (other : ∀ f, f ∈ one → ∀ g, g ∈ two → f.rank ≠ g.rank) :
    ordered (one ++ two) = ordered (two ++ one) := by
  have past : ∀ (l acc : List Frame) (f : Frame), (∀ g, g ∈ l → f.rank ≠ g.rank) →
      l.foldl (fun l f => add f l) (add f acc) = add f (l.foldl (fun l f => add f l) acc) := by
    intro l
    induction l with
    | nil => intro _ _ _; rfl
    | cons g rest ih =>
      intro acc f h
      rw [List.foldl_cons, add_commutes g f acc (Ne.symm (h g (List.mem_cons_self ..))), ih _ f (fun x hx => h x (List.mem_cons_of_mem _ hx))]; rfl
  have both : ∀ (one acc : List Frame), (∀ f, f ∈ one → ∀ g, g ∈ two → f.rank ≠ g.rank) →
      two.foldl (fun l f => add f l) (one.foldl (fun l f => add f l) acc) = one.foldl (fun l f => add f l) (two.foldl (fun l f => add f l) acc) := by
    intro one
    induction one with
    | nil => intro _ _; rfl
    | cons f rest ih =>
      intro acc h
      rw [List.foldl_cons, ih _ (fun x hx => h x (List.mem_cons_of_mem _ hx)), past two acc f (h f (List.mem_cons_self ..))]; rfl
  simpa [ordered] using both one [] other

end FerroLean.Src.FerroUIBase.StyleLists
