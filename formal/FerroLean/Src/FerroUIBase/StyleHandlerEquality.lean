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

theorem same_look_down (again again' : Option Nat → State → State) (anew : ∀ n, Same (again n) (again' n)) (g p : Nat) (l : List Nat) :
    ∀ n : Option Nat, Same (lookDown tell again g p l n) (lookDown tell' again' g p l n) := by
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
          · have goOn : ∀ m, Same (fun t => if t.generation = g then lookDown tell again g p rest (some m) t else again (some m) t)
                (fun t => if t.generation = g then lookDown tell' again' g p rest (some m) t else again' (some m) t) := fun m => by
              refine same_of (fun t _ => ?_)
              by_cases c : t.generation = g
              · exact ⟨_, _, ih (some m), by simp only [c, ite_true], by simp only [show (up t).generation = g from c, ite_true]⟩
              · exact ⟨_, _, anew (some m), by simp only [c, ite_false], by simp only [show ¬ (up t).generation = g from c, ite_false]⟩
            have next : Same
                (fun t => if (look s i).2.1 && stronger t n f.key f.rule.priority then
                  let (t, m) := match n with | some m => (t, m) | none => make t p
                  let t := write tell t m v f.rule.priority false (some f.key)
                  if t.generation = g then lookDown tell again g p rest (some m) t else again (some m) t else lookDown tell again g p rest n t)
                (fun t => if (look s i).2.1 && stronger t n f.key f.rule.priority then
                  let (t, m) := match n with | some m => (t, m) | none => make t p
                  let t := write tell' t m v f.rule.priority false (some f.key)
                  if t.generation = g then lookDown tell' again' g p rest (some m) t else again' (some m) t else lookDown tell' again' g p rest n t) := by
              refine same_of (fun t _ => ?_)
              have see : stronger (up t) n f.key f.rule.priority = stronger t n f.key f.rule.priority := by cases n <;> rfl
              by_cases c : ((look s i).2.1 && stronger t n f.key f.rule.priority) = true
              · cases n with
                | some m => exact ⟨_, _, same_then (same_set tell tell' tells m v f.rule.priority false (some f.key)) (goOn m),
                    by simp only [c, ite_true]; rfl, by simp only [see, c, ite_true]; rfl⟩
                | none =>
                  have made : Same (fun s => (make s p).1) (fun s => (make s p).1) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
                  exact ⟨_, _, same_then made (same_then (same_set tell tell' tells t.objects.length v f.rule.priority false (some f.key)) (goOn t.objects.length)),
                    by simp only [c, ite_true]; rfl, by simp only [see, c, ite_true]; rfl⟩
              · exact ⟨_, _, ih n, by simp only [c, Bool.false_eq_true, ite_false], by simp only [see, c, Bool.false_eq_true, ite_false]⟩
            exact ⟨_, _, same_then (same_look i) next, by simp only [lookDown, h, weaker, found, all]; rfl,
              by simp only [lookDown, h', weaker', found, seen, all]; rfl⟩

theorem same_look_at_again (p : Nat) (clears : Bool) (more : Nat) : ∀ n, Same (lookAtAgain tell p clears more n) (lookAtAgain tell' p clears more n) := by
  induction more with
  | zero => exact fun _ => same_id
  | succ k ih =>
    intro n
    refine same_of (fun s _ => ?_)
    cases n with
    | none => exact ⟨_, _, same_look_down tell tell' tells _ _ ih s.generation p (List.range s.frames.length).reverse none, rfl, rfl⟩
    | some n =>
      have begins : Same (change · n (begin_ clears)) (change · n (begin_ clears)) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      exact ⟨_, _, same_then begins (same_look_down tell tell' tells _ _ ih s.generation p (List.range s.frames.length).reverse (some n)), rfl, rfl⟩

theorem same_look_at (p : Nat) (clears : Bool) : Same (lookAt tell · p clears) (lookAt tell' · p clears) :=
  same_of (fun s _ => ⟨_, _, same_look_at_again tell tell' tells p clears (s.frames.length + 1) (objectOf s p), rfl, rfl⟩)

theorem same_look_for (f : Frame) : Same (lookFor tell f) (lookFor tell' f) := by
  unfold lookFor
  split
  · exact same_id
  · exact same_look_at tell tell' tells _ false
  · exact same_look_at_all tell tell' tells

theorem same_hear (i : Nat) : Same (hear tell · i) (hear tell' · i) := by
  intro s hs
  cases h : s.frames[i]? with
  | none => simp only [hear, h, show (up s).frames[i]? = none from h]; exact ⟨hs, id, fun _ => trivial⟩
  | some f =>
    have h' : (up s).frames[i]? = some f := h
    have on' : isOn (up s) f = isOn s f := rfl
    have ups : (up s).asUpstream = true := rfl
    have mine : (s.asUpstream = true) = False := by simp [hs]
    simp only [hear, h, h', on', ups, mine, true_or, and_true, false_or]
    by_cases told : f.gone = true ∨ f.told = some (isOn s f)
    · rw [ite_eq_left told]
      by_cases skips : f.gone = true ∨ (f.told = some (isOn s f) ∧ f.seen = isOn s f)
      · rw [ite_eq_left skips]; exact ⟨hs, id, fun _ => rfl⟩
      · -- A look that upstream does not make. It is remembered, so nothing more is claimed.
        rw [ite_eq_right skips]
        have isTold : (f.told == some (isOn s f)) = true := by simpa using told.resolve_left (fun x => skips (.inl x))
        have look_ := same_look_for tell tell' tells f
          { s with frames := s.frames.modify i (fun x => { x with told := some (isOn s f) }), held := s.held || f.told == some (isOn s f) } hs
        have held : (s.held || f.told == some (isOn s f)) = true := by simp [isTold]
        exact ⟨look_.1, fun _ => look_.2.1 held, fun x => by rw [look_.2.1 held] at x; cases x⟩
    · have skips : ¬ (f.gone = true ∨ (f.told = some (isOn s f) ∧ f.seen = isOn s f)) := fun x => told (x.imp id And.left)
      rw [ite_eq_right told, ite_eq_right skips]
      have quiet : (f.told == some (isOn s f)) = false := by simpa using fun x => told (.inr x)
      simp only [quiet, Bool.or_false]
      exact same_look_for tell tell' tells f { s with frames := s.frames.modify i (fun x => { x with told := some (isOn s f) }) } hs

theorem same_put (p : Nat) (v : Int) (c : Bool) : Same (put tell · p v c) (put tell' · p v c) := by
  refine same_of (fun s _ => ?_)
  cases h : objectOf s p with
  | some n => exact ⟨_, _, same_set tell tell' tells n v (if c then (object s n).priority else 0) c (object s n).giver, by simp only [put, h], by
      unfold put; rw [show objectOf (up s) p = some n from h]; rfl⟩
  | none =>
    have made : Same (fun s => (make s p).1) (fun s => (make s p).1) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    exact ⟨_, _, same_then made (same_set tell tell' tells s.objects.length v (if c then (object (make s p).1 s.objects.length).priority else 0) c
      (object (make s p).1 s.objects.length).giver), by simp only [put, h]; rfl, by unfold put; rw [show objectOf (up s) p = none from h]; rfl⟩

theorem same_classes (ofParent : Bool) : Same (classesChanged tell ofParent) (classesChanged tell' ofParent) :=
  same_loop _ _ (fun s => s.listeners.filter (fun i => (s.frames[i]?.map (fun f : Frame => f.rule.ofParent)) == some ofParent)) (fun _ => rfl) (same_hear tell tell' tells)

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
      exact ⟨_, _, same_then adds (same_classes tell tell' tells false), by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | removeClass c =>
    refine same_of (fun s _ => ?_)
    by_cases has : s.classes.contains c = true
    · have takes : Same (fun t => { t with classes := s.classes.filter (· ≠ c) }) (fun t => { t with classes := s.classes.filter (· ≠ c) }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : (up s).classes.contains c = true := has
      exact ⟨_, _, same_then takes (same_classes tell tell' tells false), by simp only [happen, has, ite_true]; rfl, by simp only [happen, has', ite_true]; rfl⟩
    · have has' : ¬ (up s).classes.contains c = true := has
      exact ⟨_, _, same_id, by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | addParentClass c =>
    refine same_of (fun s _ => ?_)
    by_cases has : s.parentClasses.contains c = true
    · exact ⟨_, _, same_id, by simp only [happen, has, ite_true, id], by simp only [happen, show (up s).parentClasses.contains c = true from has, ite_true, id]⟩
    · have adds : Same (fun t => { t with parentClasses := s.parentClasses ++ [c] }) (fun t => { t with parentClasses := s.parentClasses ++ [c] }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : ¬ (up s).parentClasses.contains c = true := has
      exact ⟨_, _, same_then adds (same_classes tell tell' tells true), by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | removeParentClass c =>
    refine same_of (fun s _ => ?_)
    by_cases has : s.parentClasses.contains c = true
    · have takes : Same (fun t => { t with parentClasses := s.parentClasses.filter (· ≠ c) }) (fun t => { t with parentClasses := s.parentClasses.filter (· ≠ c) }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : (up s).parentClasses.contains c = true := has
      exact ⟨_, _, same_then takes (same_classes tell tell' tells true), by simp only [happen, has, ite_true]; rfl, by simp only [happen, has', ite_true]; rfl⟩
    · have has' : ¬ (up s).parentClasses.contains c = true := has
      exact ⟨_, _, same_id, by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | removeRule i =>
    refine same_of (fun s _ => ?_)
    by_cases has : (s.frames[i]?.map (!·.gone)).getD false = true
    · have goes : Same (fun t => { t with frames := t.frames.modify i (fun f => { f with gone := true }), generation := t.generation + 1, listeners := t.listeners.filter (· ≠ i), rules := t.rules.filter (fun x => some x.1 ≠ t.frames[i]?.map (·.key)) })
          (fun t => { t with frames := t.frames.modify i (fun f => { f with gone := true }), generation := t.generation + 1, listeners := t.listeners.filter (· ≠ i), rules := t.rules.filter (fun x => some x.1 ≠ t.frames[i]?.map (·.key)) }) :=
        same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
      have has' : ((up s).frames[i]?.map (!·.gone)).getD false = true := has
      exact ⟨_, _, same_then goes (same_look_at_all tell tell' tells), by simp only [happen, has, ite_true]; rfl, by simp only [happen, has', ite_true]; rfl⟩
    · have has' : ¬ ((up s).frames[i]?.map (!·.gone)).getD false = true := has
      exact ⟨_, _, same_id, by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
  | addRule r =>
    have comes : Same (fun t => { t with rules := (t.rules.length + 100, r) :: t.rules, applied := false }) (fun t => { t with rules := (t.rules.length + 100, r) :: t.rules, applied := false }) :=
      same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    have goes : Same (fun t => { t with frames := t.frames.map (fun f => { f with gone := true }), generation := t.generation + 1, listeners := [] })
        (fun t => { t with frames := t.frames.map (fun f => { f with gone := true }), generation := t.generation + 1, listeners := [] }) := same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    refine same_of (fun s _ => ?_)
    by_cases none_ : s.frames.all (·.gone) = true
    · have none' : (up s).frames.all (·.gone) = true := none_
      exact ⟨_, _, comes, by simp only [happen, none_, ite_true], by simp only [happen, none', ite_true]⟩
    · have none' : ¬ (up s).frames.all (·.gone) = true := none_
      exact ⟨_, _, same_then comes (same_then goes (same_look_at_all tell tell' tells)), by simp only [happen, none_]; rfl, by simp only [happen, none']; rfl⟩
  | apply =>
    have comes : Same (fun t => { t with frames := framesOf t.rules, generation := t.generation + 1, applied := true }) (fun t => { t with frames := framesOf t.rules, generation := t.generation + 1, applied := true }) :=
      same_write _ (fun _ => ⟨rfl, rfl⟩) (fun _ => rfl)
    refine same_of (fun s _ => ?_)
    by_cases has : s.applied = true
    · exact ⟨_, _, same_id, by simp only [happen, has, ite_true, id], by simp only [happen, show (up s).applied = true from has, ite_true, id]⟩
    · have has' : ¬ (up s).applied = true := has
      exact ⟨_, _, same_then comes (same_look_at_all tell tell' tells), by simp only [happen, has]; rfl, by simp only [happen, has']; rfl⟩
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
/-- However many events and handlers there are: when no repair had to act, upstream has the same values and has told
    the same changes in the same order. -/
theorem equal_to_upstream_where_no_repair_acts (fuel : Nat) (events : List Event) (s : State) (ours : s.asUpstream = false)
    (none_ : (events.foldl (act fuel) s).held = false) : events.foldl (act fuel) (up s) = up (events.foldl (act fuel) s) :=
  (same_fold (act fuel) (act fuel) events (same_act fuel) s ours).2.2 none_

end FerroLean.Src.FerroUIBase.StyleHandlerEquality
