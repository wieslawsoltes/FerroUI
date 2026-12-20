import FerroLean.Src.FerroUIBase.StyleHandlers

/-!
  # FerroLean.Src.FerroUIBase.StyleHandlerDeviation

  The deviation from upstream for handlers that change an element while a change is told (`docs/porting/DEVIATIONS.md`): a
  style that a handler turned off gives nothing more. Everywhere else the two are equal, step by step: the same values,
  the same changes in the same order, as long as no style is turned off while its setters are offered.
-/

namespace FerroLean.Src.FerroUIBase.StyleHandlerDeviation
open FerroLean.Src.FerroUIBase.StyleHandlers

/-- The same state, going on as upstream. -/
def up (s : State) : State := { s with asUpstream := true }

/-- A part of a step and what upstream has for it: they do the same unless a setter was held back, which is remembered. -/
def Same (f g : State → State) : Prop := ∀ s, s.asUpstream = false →
  (f s).asUpstream = false ∧ (s.held = true → (f s).held = true) ∧ ((f s).held = false → g (up s) = up (f s))

theorem same_id : Same id id := fun _ h => ⟨h, id, fun _ => rfl⟩

theorem same_then {f g f' g' : State → State} (one : Same f g) (two : Same f' g') : Same (f' ∘ f) (g' ∘ g) := by
  intro s h
  obtain ⟨a, b, c⟩ := one s h
  obtain ⟨a', b', c'⟩ := two (f s) a
  refine ⟨a', fun x => b' (b x), fun x => ?_⟩
  have : (f s).held = false := by
    cases held : (f s).held with
    | false => rfl
    | true => rw [Function.comp_apply, b' held] at x; cases x
  simp only [Function.comp_apply]
  rw [c this, c' x]

/-- A step that depends on the state takes the same way in both. -/
theorem same_of {f g : State → State} (h : ∀ s, s.asUpstream = false → ∃ f' g', Same f' g' ∧ f s = f' s ∧ g (up s) = g' (up s)) : Same f g := by
  intro s hs
  obtain ⟨f', g', same, a, b⟩ := h s hs
  rw [a, b]; exact same s hs

/-- A write that upstream makes as well. -/
theorem same_write (f : State → State) (stays : ∀ s, (f s).asUpstream = s.asUpstream ∧ (f s).held = s.held) (both : ∀ s, f (up s) = up (f s)) :
    Same f f := fun s h => ⟨(stays s).1.trans h, fun x => (stays s).2.trans x, fun _ => both s⟩

theorem same_fold {α : Type} (f g : State → α → State) (l : List α) (h : ∀ a, Same (f · a) (g · a)) : Same (l.foldl f ·) (l.foldl g ·) := by
  induction l with
  | nil => exact same_id
  | cons a rest ih => exact same_then (h a) ih

/-- A loop over a list that the state has when it begins. -/
theorem same_loop {α : Type} (f g : State → α → State) (l : State → List α) (lists : ∀ s, l (up s) = l s) (h : ∀ a, Same (f · a) (g · a)) :
    Same (fun s => (l s).foldl f s) (fun s => (l s).foldl g s) := by
  intro s hs
  have one := same_fold f g (l s) h s hs
  simp only [lists]; exact one

variable (tell tell' : Tell) (tells : ∀ p v, Same (tell · p v) (tell' · p v))
include tells

theorem same_set (n : Nat) (value : Int) (k : Nat) (c : Bool) (g : Option Nat) : Same (write tell · n value k c g) (write tell' · n value k c g) := by
  refine same_of (fun s _ => ?_)
  have first : Same (change · n (fun o => { o with value := value, priority := k, current := c, giver := g }))
      (change · n (fun o => { o with value := value, priority := k, current := c, giver := g })) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
  by_cases same : (object s n).value = value
  · exact ⟨_, _, first, by simp only [write, same, ite_true], by
      have : (object (up s) n).value = value := same
      simp only [write, this, ite_true]⟩
  · exact ⟨_, _, same_then first (tells (object s n).property value), by simp only [write, same, ite_false, Function.comp_apply], by
      have : ¬ (object (up s) n).value = value := same
      simp only [write, this, ite_false, Function.comp_apply]; rfl⟩

theorem same_end (n : Nat) : Same (finish tell · n) (finish tell' · n) := by
  refine same_of (fun s _ => ?_)
  let o := object s n
  by_cases c : o.priority = 99 ∧ o.current = false
  · have first : Same (fun s => { s with values := s.values.filter (·.1 ≠ o.property) }) (fun s => { s with values := s.values.filter (·.1 ≠ o.property) }) :=
      same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    have last : Same (change · n (fun x => { x with value := default_ x.property, giver := none })) (change · n (fun x => { x with value := default_ x.property, giver := none })) :=
      same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    have c' : (object (up s) n).priority = 99 ∧ (object (up s) n).current = false := c
    by_cases d : o.value = default_ o.property
    · refine ⟨_, _, same_then first last, ?_, ?_⟩
      · have c : (object s n).priority = 99 ∧ (object s n).current = false := c
        have d : (object s n).value = default_ (object s n).property := d
        simp only [finish, c, d, and_self, ite_true, Function.comp_apply]; rfl
      · have d' : (object (up s) n).value = default_ (object (up s) n).property := d
        simp only [finish, c', d', and_self, ite_true, Function.comp_apply]; rfl
    · refine ⟨_, _, same_then first (same_then (tells o.property (default_ o.property)) last), ?_, ?_⟩
      · have c : (object s n).priority = 99 ∧ (object s n).current = false := c
        have d : ¬ (object s n).value = default_ (object s n).property := d
        simp only [finish, c, d, and_self, ite_true, ite_false, Function.comp_apply]; rfl
      · have d' : ¬ (object (up s) n).value = default_ (object (up s) n).property := d
        simp only [finish, c', d', and_self, ite_true, ite_false, Function.comp_apply]; rfl
  · refine ⟨_, _, same_id, ?_, ?_⟩
    · have c : ¬ ((object s n).priority = 99 ∧ (object s n).current = false) := c
      simp only [finish, c, ite_false, id]
    · have c' : ¬ ((object (up s) n).priority = 99 ∧ (object (up s) n).current = false) := c
      simp only [finish, c', ite_false, id]

omit tells in
theorem same_look (i : Nat) : Same (fun s => (look s i).1) (fun s => (look s i).1) := by
  refine same_write _ (fun s => ?_) (fun s => ?_)
  · unfold look
    cases s.frames[i]? with
    | none => exact ⟨rfl, rfl⟩
    | some f => dsimp only; split <;> exact ⟨rfl, rfl⟩
  · unfold look
    change (match s.frames[i]? with | none => _ | some f => _ : State × Bool × Bool).1 = _
    cases s.frames[i]? with
    | none => rfl
    | some f => dsimp only [up]; split <;> rfl

omit tells in
theorem looks_see_the_same (s : State) (i : Nat) : (look (up s) i).2 = (look s i).2 := by
  unfold look
  change (match s.frames[i]? with | none => _ | some f => _ : State × Bool × Bool).2 = _
  cases s.frames[i]? <;> rfl

theorem same_give (p i k : Nat) (v : Int) : Same (give tell · p i k v) (give tell' · p i k v) := by
  refine same_of (fun s _ => ?_)
  cases h : objectOf s p with
  | some n => exact ⟨_, _, same_set tell tell' tells n v k false (some i), by simp only [give, h], by
      unfold give; rw [show objectOf (up s) p = some n from h]⟩
  | none =>
    have made : Same (fun s => (make s p).1) (fun s => (make s p).1) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    exact ⟨_, _, same_then made (same_set tell tell' tells s.objects.length v k false (some i)), by simp only [give, h]; rfl, by
      unfold give; rw [show objectOf (up s) p = none from h]; rfl⟩

theorem same_offer (g i : Nat) (f : Frame) (x : Nat × Int) : Same (offer tell g i f · x) (offer tell' g i f · x) := by
  intro s hs
  by_cases old : s.generation = g
  · have old' : (up s).generation = g := old
    have on' : stillOn (up s) f = true := by simp [stillOn, up]
    have see : stronger (up s) (objectOf (up s) x.1) i f.rule.priority = stronger s (objectOf s x.1) i f.rule.priority := rfl
    by_cases on : stillOn s f = true
    · by_cases st : stronger s (objectOf s x.1) i f.rule.priority = true
      · simp only [offer, old, old', ne_eq, not_true_eq_false, ite_false, on, on', see, st, ite_true]
        exact same_give tell tell' tells x.1 i f.rule.priority x.2 s hs
      · simp only [offer, old, old', ne_eq, not_true_eq_false, on, on', see, st, ite_true, Bool.false_eq_true, ite_false]
        exact ⟨hs, id, fun _ => trivial⟩
    · simp only [offer, old, ne_eq, not_true_eq_false, on, Bool.false_eq_true, ite_false]
      exact ⟨hs, fun _ => trivial, fun h => by cases h⟩
  · have old' : ¬ (up s).generation = g := old
    simp only [offer, old, old', ne_eq, not_false_eq_true, ite_true]
    exact ⟨hs, id, fun _ => trivial⟩

theorem same_ask (g i : Nat) : Same (ask tell g · i) (ask tell' g · i) := by
  refine same_of (fun s _ => ?_)
  by_cases old : s.generation = g
  · have old' : (up s).generation = g := old
    have seen := looks_see_the_same s i
    by_cases on : (look s i).2.1 = true
    · have next : Same (fun s => match s.frames[i]? with | none => s | some f => f.rule.setters.foldl (offer tell g i f) s)
          (fun s => match s.frames[i]? with | none => s | some f => f.rule.setters.foldl (offer tell' g i f) s) := by
        refine same_of (fun s _ => ?_)
        cases h : s.frames[i]? with
        | none => exact ⟨_, _, same_id, rfl, by rw [show (up s).frames[i]? = none from h]; rfl⟩
        | some f => exact ⟨_, _, same_fold _ _ f.rule.setters (same_offer tell tell' tells g i f), rfl, by rw [show (up s).frames[i]? = some f from h]⟩
      exact ⟨_, _, same_then (same_look i) next, by simp only [ask, old, ne_eq, not_true_eq_false, ite_false, on, ite_true]; rfl,
        by simp only [ask, old', ne_eq, not_true_eq_false, ite_false, seen, on, ite_true]; rfl⟩
    · exact ⟨_, _, same_look i, by simp only [ask, old, ne_eq, not_true_eq_false, ite_false, on]; rfl,
        by simp only [ask, old', ne_eq, not_true_eq_false, ite_false, seen, on]; rfl⟩
  · have old' : ¬ (up s).generation = g := old
    exact ⟨_, _, same_id, by simp only [ask, old, ne_eq, not_false_eq_true, ite_true, id], by simp only [ask, old', ne_eq, not_false_eq_true, ite_true, id]⟩

omit tells in
theorem same_begin : Same beginAll beginAll :=
  same_loop _ _ (·.values) (fun _ => rfl) (fun v => same_write (change · v.2 (begin_ false)) (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl))

theorem same_look_again (more : Nat) : Same (lookAllAgain tell more) (lookAllAgain tell' more) := by
  have asks : ∀ g, Same (askAll tell g ∘ beginAll) (askAll tell' g ∘ beginAll) := fun g =>
    same_then same_begin (same_loop _ _ (fun s => (List.range s.frames.length).reverse) (fun _ => rfl) (same_ask tell tell' tells g))
  have ends : Same (endAll tell) (endAll tell') := same_loop _ _ (fun s => s.values.reverse.map (fun x : Nat × Nat => x.2)) (fun _ => rfl) (same_end tell tell' tells)
  induction more with
  | zero => exact same_of (fun s _ => ⟨_, _, same_then (asks s.generation) ends, rfl, rfl⟩)
  | succ n ih =>
    refine same_of (fun s _ => ?_)
    have next : Same (fun t => if t.generation = s.generation then endAll tell t else lookAllAgain tell n t)
        (fun t => if t.generation = s.generation then endAll tell' t else lookAllAgain tell' n t) := by
      refine same_of (fun t _ => ?_)
      by_cases c : t.generation = s.generation
      · exact ⟨_, _, ends, by simp only [c, ite_true], by simp only [show (up t).generation = s.generation from c, ite_true]⟩
      · exact ⟨_, _, ih, by simp only [c, ite_false], by simp only [show ¬ (up t).generation = s.generation from c, ite_false]⟩
    exact ⟨_, _, same_then (asks s.generation) next, rfl, rfl⟩

theorem same_look_at_all : Same (lookAll tell) (lookAll tell') :=
  same_of (fun s _ => ⟨_, _, same_look_again tell tell' tells s.frames.length, rfl, rfl⟩)

end FerroLean.Src.FerroUIBase.StyleHandlerDeviation
