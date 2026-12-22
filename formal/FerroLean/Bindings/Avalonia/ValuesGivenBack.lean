/-!
  # FerroLean.Bindings.Avalonia.ValuesGivenBack

  A property of FerroUI and the one .NET registered for the same purpose are two places of one value. .NET writes both of them in one call
  (`ferro_avalonia_slot_write_both`). What a class of FerroUI gives its own property goes to the one of .NET as well (`give_back` in `store.rs`),
  so a handler of .NET sees the text a control gave a part of its template.

  A write of .NET must not come back as one of FerroUI: a mark stands while the second of the two is written. The change that is meant takes it, so
  what a handler of that change writes is a write of its own.
-/

namespace FerroLean.Bindings.Avalonia.ValuesGivenBack

structure State where
  /-- The value of the property of FerroUI. -/
  own : Nat := 0
  /-- The value of the property of .NET. -/
  net : Nat := 0
  /-- How often a value of FerroUI went to .NET. -/
  given : Nat := 0

/-- The property of FerroUI gets `v`. `mark`: .NET has the value already. `handlers` is what the handlers write to the property, each inside the change
before it. `takes`: the change takes the mark, and not the end of the write. -/
def write (takes : Bool) (mark : Bool) (s : State) (v : Nat) : (handlers : List Nat) → State
  | [] => if v = s.own then s else if mark then { s with own := v } else { own := v, net := v, given := s.given + 1 }
  | h :: rest =>
    if v = s.own then s
    else write takes (mark && !takes) (if mark then { s with own := v } else { own := v, net := v, given := s.given + 1 }) h rest

/-- .NET gives its property a value, and the one of FerroUI in the same call. -/
def writeOfNet (takes : Bool) (s : State) (v : Nat) (handlers : List Nat) : State := write takes true { s with net := v } v handlers

theorem a_write_ends_with_one_value (handlers : List Nat) :
    ∀ (mark : Bool) (s : State) (v : Nat), (if mark then s.net = v else s.own = s.net) →
      (write true mark s v handlers).own = (write true mark s v handlers).net := by
  induction handlers with
  | nil =>
    intro mark s v is
    cases mark <;> simp only [write] <;> split <;> simp_all
  | cons h rest ih =>
    intro mark s v is
    simp only [write]
    split
    · cases mark <;> simp_all
    · cases mark
      · exact ih false _ h (by simp)
      · exact ih false _ h (by simp_all)

/-- Whoever writes, and whatever the handlers write meanwhile, both properties have one value afterwards. -/
theorem both_have_one_value (s : State) (v : Nat) (handlers : List Nat) (is : s.own = s.net) :
    (write true false s v handlers).own = (write true false s v handlers).net ∧
      (writeOfNet true s v handlers).own = (writeOfNet true s v handlers).net :=
  ⟨a_write_ends_with_one_value handlers false s v is, a_write_ends_with_one_value handlers true _ v rfl⟩

/-- What .NET writes does not come back to it. -/
theorem a_value_of_net_does_not_come_back (s : State) (v : Nat) : (writeOfNet true s v []).given = s.given := by
  simp only [writeOfNet, write]
  split <;> rfl

/-- Counterexample: a mark that stands to the end of the write hides what a handler writes. .NET has 5, and FerroUI 7. -/
theorem a_mark_that_stays_hides_a_handler :
    ((writeOfNet false {} 5 [7]).own, (writeOfNet false {} 5 [7]).net) = (7, 5) ∧
      ((writeOfNet true {} 5 [7]).own, (writeOfNet true {} 5 [7]).net) = (7, 7) := by decide

end FerroLean.Bindings.Avalonia.ValuesGivenBack
