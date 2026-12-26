import FerroLean.Src.FerroUIBase.StyleCompiled

/-!
  # FerroLean.Src.FerroUIBase.StyleSets

  The rules that match an element by its structure, as a set that elements share (I4 of the design), and the states of
  such a set (I5).

  1. A document whose rules are closed gives an element the same hits as the set compiled from its key. What the key has
     to have: the facts of the element and its templated parent, the lists in effect, and for each list whether it is
     the element's own, for a style without a selector is for that one alone.
  2. The state is found by the classes the rules ask for: the others may be what they will.
-/

namespace FerroLean.Src.FerroUIBase.StyleSets
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleCompiled

/-- A rule of a set: the style, when it is on, its setters. -/
structure Entry where
  style : Nat
  rule : Rule
  setters : Setters
  deriving Repr

def Entry.hit (classes : Side → List Nat) (places : Place → Bool) (x : Entry) : List Hit := hitOf x.style (x.rule.now classes places) x.setters

/-- The set of a list of styles. None when a rule is open: then the element takes the old way. -/
def setOf (w : World) (f : Facts) (isHost : Bool) : (Side → Option Rule) → Doc → Option (List Entry)
  | _, .done => some []
  | nest, .style id (some s) v n r => do
    let rule ← compile w f nest s .own
    let nested ← setOf w f isHost (compile w f nest s) n
    let rest ← setOf w f isHost nest r
    return ⟨id, rule, v⟩ :: nested ++ rest
  | nest, .style id none v n r => do
    let nested ← setOf w f isHost (fun _ => some .never) n
    let rest ← setOf w f isHost nest r
    return ⟨id, if isHost then .always else .never, v⟩ :: nested ++ rest
  | _, .query .. => none

/-- An element gets from a list of styles what the set of its key has: nothing else about it matters. -/
theorem a_set_is_what_the_element_gets (w : World) (f : Facts) (at_ : Side → Nat) (d : Describes w f at_) (host : Option Nat) (c : Around Match)
    (free : ∀ e, c.query e = .always) (nest : Side → Option Rule)
    (above : ∀ side r, nest side = some r → c.nest (at_ side) = r.now (classesOf w at_) (placeOf w at_))
    (doc : Doc) (set : List Entry) (h : setOf w f (host == some (at_ .own)) nest doc = some set) :
    hits w host (at_ .own) c doc = set.flatMap (Entry.hit (classesOf w at_) (placeOf w at_)) := by
  induction doc generalizing c nest set with
  | done => simp only [setOf, Option.some.injEq] at h; subst h; rfl
  | query => simp [setOf] at h
  | style id s v n r ihn ihr =>
    cases s with
    | some s =>
      simp only [setOf, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
      obtain ⟨rule, hrule, nested, hnested, rest, hrest, rfl⟩ := h
      have mine := a_compiled_rule_is_the_selector w f at_ d c free nest above s
      simp only [hits, List.cons_append, List.flatMap_cons, List.flatMap_append, Entry.hit, mine .own rule hrule]
      rw [ihn ⟨matchSel w c s, fun _ => .always⟩ (fun _ => rfl) (compile w f nest s) (fun side r hr => mine side r hr) nested hnested,
        ihr c free nest above rest hrest, List.append_assoc]
    | none =>
      simp only [setOf, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def, Option.some.injEq] at h
      obtain ⟨nested, hnested, rest, hrest, rfl⟩ := h
      simp only [hits, List.cons_append, List.flatMap_cons, List.flatMap_append, Entry.hit]
      rw [ihn ⟨fun _ => .never, fun _ => .always⟩ (fun _ => rfl) (fun _ => some .never) (fun side r hr => by simp only [Option.some.injEq] at hr; rw [← hr]; rfl) nested hnested,
        ihr c free nest above rest hrest, List.append_assoc]
      congr 1
      cases host == some (at_ .own) <;> rfl

/-- Two elements with one key differ when one of them is the host: a style without a selector. The key has to say it. -/
theorem the_key_has_to_say_who_is_the_host :
    let w : World := { base := [none], elements := [{ key := 0, kids := [1] }, { key := 0, parent := some 0 }], prop := fun _ _ => 0 }
    let own : Doc := .style 1 none [(0, .plain 5)] .done .done
    ((hits w (some 0) 0 outside own).length, (hits w (some 0) 1 outside own).length) = (1, 0) := by decide

/-! ## States -/

private theorem shorter (l : List Nat) (one : l.Nodup) : ∀ m : List Nat, (∀ x, x ∈ l → x ∈ m) → l.length ≤ m.length := by
  induction l with
  | nil => intro m _; simp
  | cons a rest ih =>
    intro m sub
    obtain ⟨out, one⟩ := List.nodup_cons.mp one
    have here := sub a (List.mem_cons_self ..)
    have := ih one (m.erase a) (fun x hx => (List.mem_erase_of_ne (by rintro rfl; exact out hx)).mpr (sub x (List.mem_cons_of_mem _ hx)))
    have len := List.length_erase_of_mem here
    have pos : 0 < m.length := List.length_pos_of_mem here
    simp only [List.length_cons]; omega

/-- The count of the original is the test of a set when nothing is there or asked for twice: so a mask may do it. -/
theorem the_count_is_a_subset (has asked : List Nat) (one : has.Nodup) (once : asked.Nodup) :
    classesMatch has asked = asked.all has.contains := by
  rw [Bool.eq_iff_iff]
  simp only [classesMatch, decide_eq_true_eq, List.all_eq_true, List.contains_iff_mem]
  constructor
  · intro enough x hx
    by_cases c : x ∈ has
    · exact c
    · have := shorter (has.filter asked.contains) (one.filter _) (asked.erase x) (fun y hy => by
        simp only [List.mem_filter, List.contains_iff_mem] at hy
        exact (List.mem_erase_of_ne (by rintro rfl; exact c hy.1)).mpr hy.2)
      have len := List.length_erase_of_mem hx
      have pos : 0 < asked.length := List.length_pos_of_mem hx
      omega
  · intro all
    exact shorter asked once _ (fun x hx => by simp only [List.mem_filter, List.contains_iff_mem]; exact ⟨all x hx, hx⟩)

/-- Classes nobody asks for do not matter, and of its place only what the rules ask: equal masks and equal bits of places
    have the same rules on, so they are one state. -/
theorem equal_masks_are_one_state (f : Formula) (one two : Side → List Nat) (at_ there : Place → Bool)
    (places : ∀ p, p ∈ f.places → at_ p = there p) (ones : ∀ s, (one s).Nodup) (twos : ∀ s, (two s).Nodup)
    (plain : f.plain) (same : ∀ s c, c ∈ f.asks s → (c ∈ one s ↔ c ∈ two s)) : f.on one at_ = f.on two there := by
  induction f with
  | place p => exact places p (by simp [Formula.places])
  | has s cs =>
    simp only [Formula.on, the_count_is_a_subset _ _ (ones s) plain, the_count_is_a_subset _ _ (twos s) plain]
    rw [Bool.eq_iff_iff]
    simp only [List.all_eq_true, List.contains_iff_mem]
    exact ⟨fun h c hc => (same s c (by simpa [Formula.asks] using hc)).mp (h c hc), fun h c hc => (same s c (by simpa [Formula.asks] using hc)).mpr (h c hc)⟩
  | and a b iha ihb =>
    simp only [Formula.on]
    rw [iha (fun p hp => places p (by simp [Formula.places, hp])) plain.1 (fun s c hc => same s c (by simp [Formula.asks, hc])),
      ihb (fun p hp => places p (by simp [Formula.places, hp])) plain.2 (fun s c hc => same s c (by simp [Formula.asks, hc]))]
  | or a b iha ihb =>
    simp only [Formula.on]
    rw [iha (fun p hp => places p (by simp [Formula.places, hp])) plain.1 (fun s c hc => same s c (by simp [Formula.asks, hc])),
      ihb (fun p hp => places p (by simp [Formula.places, hp])) plain.2 (fun s c hc => same s c (by simp [Formula.asks, hc]))]
  | not a ih => simp only [Formula.on]; rw [ih places plain (fun s c hc => same s c (by simpa [Formula.asks] using hc))]

/-- A selector that asks for a class twice is no test of a set. -/
theorem twice_is_no_set : classesMatch [1] [1, 1] = false ∧ [1, 1].all [1].contains = true := by decide

end FerroLean.Src.FerroUIBase.StyleSets
