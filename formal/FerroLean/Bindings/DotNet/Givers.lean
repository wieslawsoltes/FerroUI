/-!
  # FerroLean.Bindings.DotNet.Givers

  Who gives a value of .NET and the one FerroUI has beside it (`bindings/dotnet/native/src/store.rs`, `settled` and `tell`).

  Each side has a value of the object itself or none, and shows the nearest one above where it has none. The two sides show the
  same wherever an object is put exactly when each object has a value of its own on both sides or on neither. That both show the
  same at the moment says nothing: the value may come from above on one side only.
-/

namespace FerroLean.Bindings.DotNet.Givers

variable {V W : Type}

/-- What an object shows: the nearest value from itself up. -/
def shown (own : Nat → Option V) (path : List Nat) : Option V := path.findSome? own

/-- Each object has a value of its own on both sides, or on neither. -/
def Settled (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W) : Prop := ∀ n, ferro n = (net n).map form

/-- A write, or a taking away, on one side. -/
def write (own : Nat → Option V) (at_ : Nat) (value : Option V) : Nat → Option V := fun n => if n = at_ then value else own n

/-- Wherever an object is, both sides show the same: what is inherited needs not be given. -/
theorem settled_sides_show_the_same (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W)
    (settled : Settled form net ferro) (path : List Nat) : shown ferro path = (shown net path).map form := by
  induction path with
  | nil => rfl
  | cons n rest ih =>
    unfold shown at *
    simp only [List.findSome?, settled n]
    cases net n with
    | none => simpa using ih
    | some value => rfl

/-- `settled`: a write that both sides follow keeps them so, whether it changes what is shown or not. -/
theorem a_write_on_both_sides_settles (form : V → W) (net : Nat → Option V) (ferro : Nat → Option W)
    (settled : Settled form net ferro) (at_ : Nat) (value : Option V) :
    Settled form (write net at_ value) (write ferro at_ (value.map form)) := by
  intro n
  unfold write
  by_cases h : n = at_
  · simp [h]
  · simp [h, settled n]

/-- To leave out the write that changes nothing now is an error: the object 1 below 0 has the value of 0 as its own in .NET only,
and shows none in FerroUI when it is taken from there. -/
theorem an_equal_value_is_no_giver :
    ∃ (net ferro : Nat → Option Nat), shown ferro [1, 0] = shown net [1, 0] ∧ shown ferro [1] ≠ shown net [1] :=
  ⟨fun _ => some 7, fun n => if n = 0 then some 7 else none, by decide⟩

/-- What .NET reads (`is_beside`): the nearest element with a value on either side counts, and the object of .NET where it has both. But where a template
`brought` the values of a control, whose theme gave that of FerroUI alone, none says only that the application gave nothing: the one of FerroUI counts (`is_brought`). -/
def read (brought : Nat → Bool) (net : Nat → Option V) (ferro : Nat → Option W) (path : List Nat) : Option (V ⊕ W) :=
  path.findSome? fun n => if brought n then (ferro n).map Sum.inr else (net n).map Sum.inl <|> (ferro n).map Sum.inr

/-- FerroUI may have values of its own, of a theme or a class, as long as it follows each one of .NET that no template brought: what is read is what
FerroUI shows. -/
theorem what_is_read_is_what_is_shown (form : V → W) (brought : Nat → Bool) (net : Nat → Option V) (ferro : Nat → Option W)
    (follows : ∀ n v, brought n = false → net n = some v → ferro n = some (form v)) (path : List Nat) :
    (read brought net ferro path).map (Sum.elim form id) = shown ferro path := by
  induction path with
  | nil => rfl
  | cons n rest ih =>
    unfold read shown at *
    simp only [List.findSome?]
    cases of_template : brought n with
    | true =>
      cases there : ferro n with
      | some value => simp
      | none => simpa using ih
    | false =>
      cases here : net n with
      | some value => simp [follows n value of_template here]
      | none =>
        cases there : ferro n with
        | some value => simp
        | none => simpa using ih

/-- To take .NET's none for a value there is an error: the part of a template shows a color of the theme, and .NET read none. -/
theorem what_a_template_brings_is_no_none :
    ∃ (net ferro : Nat → Option Nat), read (fun _ => false) net ferro [0] = some (Sum.inl 0) ∧ shown ferro [0] = some 8 :=
  ⟨fun _ => some 0, fun _ => some 8, by decide⟩

/-- To look at the side of .NET first, and at the other one only where that shows nothing, is an error: below a window with a value of
.NET an element has one of its theme. -/
theorem the_nearer_one_counts :
    ∃ (net ferro : Nat → Option Nat), (∀ n v, net n = some v → ferro n = some v) ∧ shown net [1, 0] ≠ shown ferro [1, 0] :=
  ⟨fun n => if n = 0 then some 7 else none, fun n => if n = 0 then some 7 else some 8, by simp, by decide⟩

end FerroLean.Bindings.DotNet.Givers
