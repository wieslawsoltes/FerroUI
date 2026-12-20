import FerroLean.Src.FerroUIBase.StyleHandlerDeviation

/-!
  # FerroLean.Src.FerroUIBase.StyleHandlerEquality

  The second half of `StyleHandlerDeviation`: the look at one property, the classes and whole events, with handlers in
  handlers.
-/

namespace FerroLean.Src.FerroUIBase.StyleHandlerEquality
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleHandlers FerroLean.Src.FerroUIBase.StyleHandlerDeviation

variable (tell tell' : Tell) (tells : ∀ p v, Same (tell · p v) (tell' · p v))
include tells

theorem same_finish_one (n : Option Nat) : Same (fun s => (n.map (finish tell s)).getD s) (fun s => (n.map (finish tell' s)).getD s) := by
  cases n with
  | none => exact same_id
  | some n => exact same_end tell tell' tells n

theorem same_look_down (p : Nat) (l : List Nat) : ∀ n : Option Nat, Same (lookDown tell p l n) (lookDown tell' p l n) := by
  induction l with
  | nil => intro n; exact same_finish_one tell tell' tells n
  | cons i rest ih =>
    intro n
    refine same_of (fun s _ => ?_)
    cases h : s.frames[i]? with
    | none => exact ⟨_, _, same_id, by simp only [lookDown, h, id], by simp only [lookDown, show (up s).frames[i]? = none from h, id]⟩
    | some f =>
      have h' : (up s).frames[i]? = some f := h
      by_cases weaker : (n.map (fun n => decide ((object s n).priority < f.rule.priority))).getD false = true
      · have weaker' : (n.map (fun n => decide ((object (up s) n).priority < f.rule.priority))).getD false = true := weaker
        exact ⟨_, _, same_finish_one tell tell' tells n, by simp only [lookDown, h, weaker, ite_true], by simp only [lookDown, h', weaker', ite_true]⟩
      · have weaker' : ¬ (n.map (fun n => decide ((object (up s) n).priority < f.rule.priority))).getD false = true := weaker
        cases found : f.rule.setters.lookup p with
        | none => exact ⟨_, _, ih n, by simp only [lookDown, h, weaker, found]; rfl, by simp only [lookDown, h', weaker', found]; rfl⟩
        | some v =>
          have seen := looks_see_the_same s i
          by_cases all : ((look s i).2.2 && decide (f.rule.setters.length > 1)) = true
          · exact ⟨_, _, same_then (same_look i) (same_look_at_all tell tell' tells), by simp only [lookDown, h, weaker, found, all, ite_true]; rfl,
              by simp only [lookDown, h', weaker', found, seen, all, ite_true]; rfl⟩
          · have next : Same
                (fun t => if (look s i).2.1 && stronger t n i f.rule.priority then
                  let (t, m) := match n with | some m => (t, m) | none => make t p
                  lookDown tell p rest (some m) (write tell t m v f.rule.priority false (some i)) else lookDown tell p rest n t)
                (fun t => if (look s i).2.1 && stronger t n i f.rule.priority then
                  let (t, m) := match n with | some m => (t, m) | none => make t p
                  lookDown tell' p rest (some m) (write tell' t m v f.rule.priority false (some i)) else lookDown tell' p rest n t) := by
              refine same_of (fun t _ => ?_)
              have see : stronger (up t) n i f.rule.priority = stronger t n i f.rule.priority := by cases n <;> rfl
              by_cases c : ((look s i).2.1 && stronger t n i f.rule.priority) = true
              · cases n with
                | some m => exact ⟨_, _, same_then (same_set tell tell' tells m v f.rule.priority false (some i)) (ih (some m)),
                    by simp only [c, ite_true]; rfl, by simp only [see, c, ite_true]; rfl⟩
                | none =>
                  have made : Same (fun s => (make s p).1) (fun s => (make s p).1) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
                  exact ⟨_, _, same_then made (same_then (same_set tell tell' tells t.objects.length v f.rule.priority false (some i)) (ih (some t.objects.length))),
                    by simp only [c, ite_true]; rfl, by simp only [see, c, ite_true]; rfl⟩
              · exact ⟨_, _, ih n, by simp only [c, Bool.false_eq_true, ite_false], by simp only [see, c, Bool.false_eq_true, ite_false]⟩
            exact ⟨_, _, same_then (same_look i) next, by simp only [lookDown, h, weaker, found, all]; rfl,
              by simp only [lookDown, h', weaker', found, seen, all]; rfl⟩

theorem same_look_at (p : Nat) (clears : Bool) : Same (lookAt tell · p clears) (lookAt tell' · p clears) := by
  refine same_of (fun s _ => ?_)
  cases h : objectOf s p with
  | none => exact ⟨_, _, same_look_down tell tell' tells p (List.range s.frames.length).reverse none, by simp only [lookAt, h]; rfl, by
      unfold lookAt; rw [show objectOf (up s) p = none from h]; rfl⟩
  | some n =>
    have begins : Same (change · n (begin_ clears)) (change · n (begin_ clears)) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    exact ⟨_, _, same_then begins (same_look_down tell tell' tells p (List.range s.frames.length).reverse (some n)), by simp only [lookAt, h]; rfl, by
      unfold lookAt; rw [show objectOf (up s) p = some n from h]; rfl⟩

theorem same_hear (i : Nat) : Same (hear tell · i) (hear tell' · i) := by
  refine same_of (fun s _ => ?_)
  cases h : s.frames[i]? with
  | none => exact ⟨_, _, same_id, by simp only [hear, h, id], by simp only [hear, show (up s).frames[i]? = none from h, id]⟩
  | some f =>
    have h' : (up s).frames[i]? = some f := h
    by_cases told : f.told = some (classesMatch s.classes f.rule.asks)
    · have told' : f.told = some (classesMatch (up s).classes f.rule.asks) := told
      exact ⟨_, _, same_id, by simp only [hear, h, ← told, ite_true, id], by simp only [hear, h', ← told', ite_true, id]⟩
    · have told' : ¬ f.told = some (classesMatch (up s).classes f.rule.asks) := told
      have first : Same (fun t => { t with frames := t.frames.modify i (fun x => { x with told := some (classesMatch s.classes f.rule.asks) }) })
          (fun t => { t with frames := t.frames.modify i (fun x => { x with told := some (classesMatch s.classes f.rule.asks) }) }) :=
        same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      match sets : f.rule.setters with
      | [] => exact ⟨_, _, first, by simp only [hear, h, told, ite_false, sets], by simp only [hear, h', told', ite_false, sets]; rfl⟩
      | [(p, v)] => exact ⟨_, _, same_then first (same_look_at tell tell' tells p false), by simp only [hear, h, told, ite_false, sets]; rfl,
          by simp only [hear, h', told', ite_false, sets]; rfl⟩
      | a :: b :: rest => exact ⟨_, _, same_then first (same_look_at_all tell tell' tells), by simp only [hear, h, told, ite_false, sets]; rfl,
          by simp only [hear, h', told', ite_false, sets]; rfl⟩

theorem same_put (p : Nat) (v : Int) (c : Bool) : Same (put tell · p v c) (put tell' · p v c) := by
  refine same_of (fun s _ => ?_)
  cases h : objectOf s p with
  | some n => exact ⟨_, _, same_set tell tell' tells n v (if c then (object s n).priority else 0) c (object s n).giver, by simp only [put, h], by
      unfold put; rw [show objectOf (up s) p = some n from h]; rfl⟩
  | none =>
    have made : Same (fun s => (make s p).1) (fun s => (make s p).1) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    exact ⟨_, _, same_then made (same_set tell tell' tells s.objects.length v (if c then (object (make s p).1 s.objects.length).priority else 0) c
      (object (make s p).1 s.objects.length).giver), by simp only [put, h]; rfl, by unfold put; rw [show objectOf (up s) p = none from h]; rfl⟩

theorem same_classes : Same (classesChanged tell) (classesChanged tell') :=
  same_loop _ _ (·.listeners) (fun _ => rfl) (same_hear tell tell' tells)

theorem same_event (e : Event) : Same (happen tell · e) (happen tell' · e) := by
  cases e with
  | enter => exact same_look_at_all tell tell' tells
  | set p v => exact same_put tell tell' tells p v false
  | current p v => exact same_put tell tell' tells p v true
  | addClass c =>
    refine same_of (fun s _ => ?_)
    by_cases has : s.classes.contains c = true
    · exact ⟨_, _, same_id, by simp only [happen, has, ite_true, id], by simp only [happen, show (up s).classes.contains c = true from has, ite_true, id]⟩
    · have adds : Same (fun t => { t with classes := s.classes ++ [c] }) (fun t => { t with classes := s.classes ++ [c] }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : ¬ (up s).classes.contains c = true := has
      exact ⟨_, _, same_then adds (same_classes tell tell' tells), by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | removeClass c =>
    refine same_of (fun s _ => ?_)
    by_cases has : s.classes.contains c = true
    · have takes : Same (fun t => { t with classes := s.classes.filter (· ≠ c) }) (fun t => { t with classes := s.classes.filter (· ≠ c) }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : (up s).classes.contains c = true := has
      exact ⟨_, _, same_then takes (same_classes tell tell' tells), by simp only [happen, has, ite_true]; rfl, by simp only [happen, has', ite_true]; rfl⟩
    · have has' : ¬ (up s).classes.contains c = true := has
      exact ⟨_, _, same_id, by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | clear p =>
    refine same_of (fun s _ => ?_)
    cases h : objectOf s p with
    | none => exact ⟨_, _, same_id, by simp only [happen, h, id], by simp only [happen, show objectOf (up s) p = none from h, id]⟩
    | some n =>
      have h' : objectOf (up s) p = some n := h
      by_cases c : (object s n).priority = 0 ∨ (object s n).current = true
      · have c' : (object (up s) n).priority = 0 ∨ (object (up s) n).current = true := c
        have first : Same (change · n (fun o => { o with current := false })) (change · n (fun o => { o with current := false })) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
        exact ⟨_, _, same_then first (same_look_at tell tell' tells p true), by simp only [happen, h, c, ite_true]; rfl, by simp only [happen, h', c', ite_true]; rfl⟩
      · have c' : ¬ ((object (up s) n).priority = 0 ∨ (object (up s) n).current = true) := c
        exact ⟨_, _, same_id, by simp only [happen, h, c, ite_false, id], by simp only [happen, h', c', ite_false, id]⟩

omit tells in
/-- Whole events, with handlers in handlers. -/
theorem same_act (fuel : Nat) : ∀ e, Same (act fuel · e) (act fuel · e) := by
  have notes : ∀ p v, Same (fun s => { s with changes := s.changes ++ [(p, v)] }) (fun s => { s with changes := s.changes ++ [(p, v)] }) :=
    fun p v => same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
  induction fuel with
  | zero => exact fun e => same_event _ _ notes e
  | succ n ih =>
    refine fun e => same_event _ _ (fun p v => ?_) e
    refine same_then (notes p v) (f' := fun s => match s.handlers.find? (fun h => h.property = p ∧ h.value = v) with
      | some h => act n { s with handlers := s.handlers.erase h } h.event | none => s) (g' := fun s => match s.handlers.find? (fun h => h.property = p ∧ h.value = v) with
      | some h => act n { s with handlers := s.handlers.erase h } h.event | none => s) (same_of (fun s _ => ?_))
    cases h : s.handlers.find? (fun h => h.property = p ∧ h.value = v) with
    | none => exact ⟨_, _, same_id, rfl, by rw [show (up s).handlers.find? (fun h => h.property = p ∧ h.value = v) = none from h]; rfl⟩
    | some x =>
      have takes : Same (fun t => { t with handlers := s.handlers.erase x }) (fun t => { t with handlers := s.handlers.erase x }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      exact ⟨_, _, same_then takes (ih x.event), rfl, by rw [show (up s).handlers.find? (fun h => h.property = p ∧ h.value = v) = some x from h]; rfl⟩

omit tells in
/-- However many events and handlers there are: when no setter had to be held back, upstream has the same values and has told
    the same changes in the same order. -/
theorem equal_to_upstream_unless_a_style_was_turned_off_while_it_gave (fuel : Nat) (events : List Event) (s : State) (ours : s.asUpstream = false)
    (none_ : (events.foldl (act fuel) s).held = false) : events.foldl (act fuel) (up s) = up (events.foldl (act fuel) s) :=
  (same_fold (act fuel) (act fuel) events (same_act fuel) s ours).2.2 none_

end FerroLean.Src.FerroUIBase.StyleHandlerEquality
