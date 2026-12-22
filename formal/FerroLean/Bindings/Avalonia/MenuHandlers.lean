/-!
  # FerroLean.Bindings.Avalonia.MenuHandlers

  The handler of the input of a menu is an object of FerroUI, that of an application too (`native/src/members_menus.rs`). .NET has the object
  of it, and is asked for the members its class overrides.

  * Each member runs in one place: in the class of the application where it overrides the member, else in FerroUI.
  * What a class overrides crosses once, as a bit for each of its members.
  * FerroUI keeps nothing of .NET alive, and what it has holds nothing that holds it while the handler is not attached.
-/

namespace FerroLean.Bindings.Avalonia.MenuHandlers

/-- `Overridden` of the class: a bit for each member it overrides. -/
def bits (members : List Nat) : Nat := members.foldr (fun member bits => bits ||| 1 <<< member) 0

/-- `asks`: the bit of a member says whether the class overrides it. -/
theorem a_bit_for_each_member (members : List Nat) (member : Nat) : (bits members).testBit member = true ↔ member ∈ members := by
  induction members with
  | nil => simp [bits]
  | cons one rest ih =>
    show ((bits rest ||| 1 <<< one).testBit member = true) ↔ _
    rw [Nat.testBit_or, Bool.or_eq_true, ih, Nat.one_shiftLeft, Nat.testBit_two_pow, decide_eq_true_eq, List.mem_cons]
    constructor
    · rintro (before | same)
      · exact Or.inr before
      · exact Or.inl (by omega)
    · rintro (same | before)
      · exact Or.inr (by omega)
      · exact Or.inl before

/-- How often a member runs in the class of the application and in FerroUI. `base` is how often the class calls what it overrides. -/
structure Ran where
  net : Nat
  ferro : Nat
  deriving DecidableEq

def event (overridden attached : Bool) (base : Nat) : Ran := if overridden && attached then ⟨1, base⟩ else ⟨0, 1⟩

theorem not_overridden_it_runs_in_the_library (attached : Bool) (base : Nat) : event false attached base = ⟨0, 1⟩ := rfl

/-- FerroUI does nothing by itself where the class overrides the member: what `base.` calls does not ask again. -/
theorem overridden_it_runs_once (base : Nat) : event true true base = ⟨1, base⟩ := rfl

/-- What holds what, strongly. -/
inductive Part where
  | net | menu | given | handler | delay
  deriving DecidableEq

/-- The object of .NET and the menu have the handler; the delay function has it weakly, and asks the menu it is attached to. -/
def holds (attached : Bool) : List (Part × Part) :=
  [(.net, .handler), (.menu, .given), (.given, .handler), (.handler, .delay)] ++ if attached then [(.handler, .menu)] else []

def depth : Part → Nat
  | .net => 4 | .menu => 3 | .given => 2 | .handler => 1 | .delay => 0

/-- Detached, everything is held by something further up alone, so it goes when that does; and nothing holds the object of .NET. -/
theorem detached_nothing_holds_itself : ∀ held ∈ holds false, depth held.2 < depth held.1 ∧ held.2 ≠ .net := by decide

/-- Counterexample: a handler that is attached holds the menu that holds it. A menu detaches its handler when it leaves its tree. -/
theorem attached_the_two_hold_each_other :
    (Part.menu, Part.given) ∈ holds true ∧ (Part.given, Part.handler) ∈ holds true ∧ (Part.handler, Part.menu) ∈ holds true := by decide

/-- An action FerroUI has run after a delay: .NET takes the handle and frees it with the object it has for it, else FerroUI frees it at once. -/
def frees (taken : Bool) (runs : Nat) : Nat × Nat := if taken then (1, runs) else (1, 0)

/-- It is freed once, however often .NET runs it. -/
theorem an_action_is_freed_once (taken : Bool) (runs : Nat) : (frees taken runs).1 = 1 := by cases taken <;> rfl

end FerroLean.Bindings.Avalonia.MenuHandlers
