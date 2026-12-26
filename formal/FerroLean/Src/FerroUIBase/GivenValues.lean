/-!
  # FerroLean.Src.FerroUIBase.GivenValues

  The values .NET gives an object for a property at a priority (`GivenValues` in `src/FerroUI.Base/language_binding.rs`). The store lets
  an entry rest that another value hides, and asks it when it looks for a value again.

  The entry of a single value has the last one it was given (`Entry`). An observable or a binding is followed only while its entry goes on:
  it hears that the entry rests, and gives the value it has by then when it is asked (`Listener`; `GivenThere::follow`).

  Both are the same to whoever has the property: `same_answers` for what the store finds when it asks, `same_told` for what it is told.
-/

namespace FerroLean.Src.FerroUIBase.GivenValues

inductive Op (V : Type) where
  /-- .NET gives a value. -/
  | give (value : V)
  /-- The store asks for the value. An entry that rests goes on, and nobody is told. -/
  | ask
  /-- Another value hides the entry: it rests. -/
  | rest

/-- The entry that has its values given (`BoxedBindingEntry::give`). -/
structure Entry (V : Type) where
  goesOn : Bool
  value : Option V
  /-- The values the store was told of. -/
  told : List V

variable {V : Type} [DecidableEq V]

def step (e : Entry V) : Op V → Entry V
  | .give v =>
    if e.value = some v then e
    else { e with value := some v, told := if e.goesOn then v :: e.told else e.told }
  | .ask => { e with goesOn := true }
  | .rest => { e with goesOn := false }

/-- An entry whose source is followed while it goes on. `last` is what the source has, whoever follows it. -/
structure Listener (V : Type) where
  last : Option V
  goesOn : Bool
  value : Option V
  told : List V

def listen (l : Listener V) : Op V → Listener V
  | .give v =>
    if l.goesOn then
      if l.value = some v then { l with last := some v }
      else { l with last := some v, value := some v, told := v :: l.told }
    else { l with last := some v }
  | .ask => if l.goesOn then l else { l with goesOn := true, value := l.last }
  | .rest => { l with goesOn := false }

/-- What both have in common at every time. -/
structure Same (e : Entry V) (l : Listener V) : Prop where
  goesOn : e.goesOn = l.goesOn
  last : e.value = l.last
  heard : l.goesOn = true → l.value = l.last
  told : e.told = l.told

theorem same_step (e : Entry V) (l : Listener V) (h : Same e l) (op : Op V) : Same (step e op) (listen l op) := by
  obtain ⟨on, last, heard, told⟩ := h
  cases op with
  | give v =>
    cases hl : l.goesOn with
    | true =>
      have hv := heard hl
      by_cases hs : e.value = some v
      · have hw : l.value = some v := by rw [hv, ← last]; exact hs
        simp only [step, listen, hs, hl, hw, ite_true]
        exact ⟨by rw [on, hl], hs, fun _ => rfl, told⟩
      · have hw : ¬ l.value = some v := by rw [hv, ← last]; exact hs
        simp only [step, listen, hs, hl, hw, ite_true, ite_false, on]
        exact ⟨rfl, rfl, fun _ => rfl, by rw [told]⟩
    | false =>
      by_cases hs : e.value = some v
      · simp only [step, listen, hs, hl, ite_true, Bool.false_eq_true, ite_false]
        exact ⟨by rw [on, hl], hs, fun hf => absurd hf (by simp), told⟩
      · simp only [step, listen, hs, hl, Bool.false_eq_true, ite_false, on]
        exact ⟨rfl, rfl, fun hf => absurd hf (by simp), told⟩
  | ask =>
    cases hl : l.goesOn with
    | true =>
      simp only [step, listen, hl, ite_true]
      exact ⟨hl.symm, last, fun _ => heard hl, told⟩
    | false =>
      simp only [step, listen, hl]
      exact ⟨rfl, last, fun _ => rfl, told⟩
  | rest => exact ⟨rfl, last, fun hf => absurd hf (by simp [listen]), told⟩

def nothing : Entry V := ⟨false, none, []⟩
def nobody : Listener V := ⟨none, false, none, []⟩

theorem same (ops : List (Op V)) (e : Entry V) (l : Listener V) (h : Same e l) : Same (ops.foldl step e) (ops.foldl listen l) := by
  induction ops generalizing e l with
  | nil => exact h
  | cons op ops ih => exact ih _ _ (same_step e l h op)

theorem same_from_the_start (ops : List (Op V)) : Same (ops.foldl step nothing) (ops.foldl listen (nobody : Listener V)) :=
  same ops _ _ ⟨rfl, rfl, fun hf => absurd hf (by simp [nobody]), rfl⟩

/-- After every history the store finds the same value, whether the entry has its values itself or listens to a source that repeats the last. -/
theorem same_answers (ops : List (Op V)) :
    (step (ops.foldl step nothing) .ask).value = (listen (ops.foldl listen (nobody : Listener V)) .ask).value := by
  have h := same_step _ _ (same_from_the_start ops) (Op.ask : Op V)
  have on : (listen (ops.foldl listen (nobody : Listener V)) .ask).goesOn = true := by
    simp only [listen]; split
    · assumption
    · rfl
  rw [h.last, h.heard on]

/-- The store is told of the same values in the same order. -/
theorem same_told (ops : List (Op V)) : (ops.foldl step nothing).told = (ops.foldl listen (nobody : Listener V)).told :=
  (same_from_the_start ops).told

/-- An entry that rests tells nobody. -/
theorem nobody_hears_what_rests (e : Entry V) (v : V) (h : e.goesOn = false) : (step e (.give v)).told = e.told := by
  simp only [step]; split
  · rfl
  · simp [h]

end FerroLean.Src.FerroUIBase.GivenValues
