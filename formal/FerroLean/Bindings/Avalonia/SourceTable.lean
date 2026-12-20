/-!
  # FerroLean.Bindings.Avalonia.SourceTable

  The table of the sources of values (`bindings/avalonia/native/src/store.rs`). The store of an object owns a source;
  the table has weak references under numbers: the place, and above it how often the place was used, in 31 bits. A
  place is free when its source ended, or when a sweep before the table grows finds the source gone.
-/

namespace FerroLean.Bindings.Avalonia.SourceTable

/-- The uses a number can tell apart (`& 0x7fff_ffff`). -/
def wrap : Nat := 2 ^ 31

structure Table where
  /-- How often a place was used; the code has it modulo `wrap`. -/
  uses : Nat → Nat
  entry : Nat → Option Nat
  /-- Which source had a place in which use: what the code does not know. -/
  given : Nat → Nat → Option Nat

def start : Table := ⟨fun _ => 0, fun _ => none, fun _ _ => none⟩

inductive Op where
  /-- A source is put into a free place. -/
  | add (place source : Nat)
  /-- Its source ended, or a sweep found it gone. -/
  | free (place : Nat)

def step (t : Table) : Op → Table
  | .add place source =>
    if t.entry place = none then
      { t with entry := fun p => if p = place then some source else t.entry p
               given := fun p u => if p = place ∧ u = t.uses place then some source else t.given p u }
    else t
  | .free place =>
    if t.entry place = none then t else
    { t with entry := fun p => if p = place then none else t.entry p
             uses := fun p => if p = place then t.uses place + 1 else t.uses p }

def run (ops : List Op) : Table := ops.foldl step start

/-- `Sources::place`: what a number finds. -/
def find (t : Table) (place uses : Nat) : Option Nat := if t.uses place % wrap = uses % wrap then t.entry place else none

structure Sound (t : Table) : Prop where
  past : ∀ p u s, t.given p u = some s → u ≤ t.uses p
  here : ∀ p s, t.entry p = some s → t.given p (t.uses p) = some s
  fresh : ∀ p, t.entry p = none → t.given p (t.uses p) = none

theorem step_is_sound (t : Table) (h : Sound t) (op : Op) : Sound (step t op) := by
  cases op with
  | add place source =>
    simp only [step]; split
    · rename_i free
      constructor
      · intro p u s hg
        simp only at hg ⊢; split at hg
        · rename_i e; rw [e.1, e.2]; exact Nat.le_refl _
        · exact h.past p u s hg
      · intro p s he
        simp only at he ⊢; split at he
        · rename_i e; subst e; simpa using he
        · rename_i e; simp only [e, false_and, ite_false]; exact h.here p s he
      · intro p he
        simp only at he ⊢; split at he
        · cases he
        · rename_i e; simp only [e, false_and, ite_false]; exact h.fresh p he
    · exact h
  | free place =>
    simp only [step]; split
    · exact h
    · constructor
      · intro p u s hg
        simp only; split
        · rename_i e; subst e; exact Nat.le_succ_of_le (h.past p u s hg)
        · exact h.past p u s hg
      · intro p s he
        simp only at he ⊢; split at he
        · cases he
        · rename_i e; simp only [e, ite_false]; exact h.here p s he
      · intro p he
        simp only at he ⊢; split
        · rename_i e; subst e
          cases hg : t.given p (t.uses p + 1) with
          | none => rfl
          | some s => have := h.past p _ s hg; omega
        · rename_i e; simp only [e, ite_false] at he; exact h.fresh p he

theorem every_table_is_sound (ops : List Op) : Sound (run ops) := by
  suffices ∀ t, Sound t → Sound (ops.foldl step t) from this _ ⟨by simp [start], by simp [start], by simp [start]⟩
  induction ops with
  | nil => exact fun _ h => h
  | cons op rest ih => exact fun _ h => ih _ (step_is_sound _ h op)

/-- A number finds the source it was given for, or none, until its place was used 2³¹ times more. -/
theorem an_old_number_finds_no_other_source (ops : List Op) (place uses source : Nat)
    (given : (run ops).given place uses = some source) (recent : (run ops).uses place < uses + wrap) :
    find (run ops) place uses = none ∨ find (run ops) place uses = some source := by
  have h := every_table_is_sound ops
  unfold find
  split
  · rename_i same
    have le := h.past place uses source given
    have eq : (run ops).uses place = uses := by
      have a := Nat.div_add_mod ((run ops).uses place) wrap
      have b := Nat.div_add_mod uses wrap
      have c : uses / wrap ≤ (run ops).uses place / wrap := Nat.div_le_div_right le
      have d : (run ops).uses place / wrap < uses / wrap + 1 := by
        apply Nat.lt_of_mul_lt_mul_left (a := wrap)
        rw [Nat.mul_add]
        omega
      have e : (run ops).uses place / wrap = uses / wrap := by omega
      rw [e, same] at a
      omega
    cases he : (run ops).entry place with
    | none => exact .inl rfl
    | some s =>
      have := h.here place s he
      rw [eq, given] at this
      exact .inr this.symm
  · exact .inl rfl

/-- The places a run of adds looks at when sources are dropped one at a time and nobody ends them. `live` sources fill
    the table; before each add one of them went. `grows` says whether a sweep that finds little lets the table grow. -/
def looked (grows : Bool) (live : Nat) : Nat → Nat → Nat
  | _, 0 => 0
  | room, adds + 1 => if room = 0 then live + looked grows live (if grows then live else 0) adds else looked grows live (room - 1) adds

/-- The code sweeps the whole table for each add once it is full of living sources: `adds` times `live` places. -/
theorem full_table_is_swept_for_each_add (live adds : Nat) : looked false live 0 adds = adds * live := by
  induction adds with
  | zero => simp [looked]
  | succ n ih => simp only [looked, ite_true, Bool.false_eq_true, ite_false, ih, Nat.succ_mul]; omega

/-- A table that also grows when a sweep finds little looks at no more than one place for each add, and at the table
    once. -/
theorem table_that_grows_is_swept_rarely (live adds room : Nat) (fits : room ≤ live) :
    looked true live room adds + room ≤ adds + live := by
  induction adds generalizing room with
  | zero => simpa [looked] using fits
  | succ n ih =>
    simp only [looked]
    split
    · have := ih live (Nat.le_refl _)
      simp only [ite_true]
      omega
    · have := ih (room - 1) (by omega)
      omega

end FerroLean.Bindings.Avalonia.SourceTable
