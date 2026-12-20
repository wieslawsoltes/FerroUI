import FerroLean.Bindings.Avalonia.Lifetimes

/-!
  # FerroLean.Bindings.Avalonia.LifetimeRules

  The rules every life keeps: nothing is freed while somebody holds it, what nobody holds is freed without anybody
  asking after a bounded number of turns of the collector and the dispatcher, and freed is the end. What breaks one
  today is named in `debts`; the build fails when that list is not exact.
-/

namespace FerroLean.Bindings.Avalonia.LifetimeRules
open FerroLean.Bindings.Avalonia.Lifetimes

inductive Rule where
  | freedOnlyUnheld | endsByItself | endIsTheEnd
  deriving DecidableEq, Repr

def last (l : Life) : Nat := l.stages.length - 1
def heldAt (l : Life) (i : Nat) : Bool := (l.stages[i]?.map (·.held)).getD false

/-- Whether a turn happens without code of the application and without another one of the kind. -/
def ofItself (t : Turn) : Bool := t.cause == .collector || t.cause == .dispatcher || t.cause == .atOnce

/-- The stage after the next turn that happens of itself. -/
def next (l : Life) (i : Nat) : Nat :=
  ((l.turns.find? (fun t => t.before == i && ofItself t && t.after != i)).map (·.after)).getD i

/-- The stage after so many turns. -/
def settle (l : Life) : Nat → Nat → Nat
  | 0, i => i
  | n + 1, i => settle l n (next l i)

/-- The most turns that memory nobody holds may need. -/
def bound : Nat := 2

def keeps (l : Life) : Rule → Bool
  | .freedOnlyUnheld => l.turns.all (fun t => t.after != last l || t.before == last l || !(heldAt l t.before) || t.cause == .asked)
  | .endsByItself => (List.range l.stages.length).all (fun i => heldAt l i || settle l bound i == last l)
  | .endIsTheEnd => l.turns.all (fun t => t.before != last l) && l.stages.getLast? == some gone

def breaches (lives : List Life) : List (Kind × Rule) :=
  lives.flatMap (fun l => ([.freedOnlyUnheld, .endsByItself, .endIsTheEnd].filter (fun r => !(keeps l r))).map (fun r => (l.kind, r)))

/-- What breaks a rule today. -/
def debts : List (Kind × Rule) :=
  [(.weakHandle, .freedOnlyUnheld), (.enumSource, .endsByItself), (.template, .freedOnlyUnheld), (.text, .endsByItself)]

theorem lifetime_breaches_are_the_named_debts : breaches today = debts := by decide

theorem planned_lives_break_no_rule : breaches planned = [] := by decide

/-- A crowd of things in their stages, after `bound` turns of the collector and the dispatcher. -/
def settled (crowd : List (Life × Nat)) : List (Life × Nat) := crowd.map (fun e => (e.1, settle e.1 bound e.2))

def alive (crowd : List (Life × Nat)) : Nat := (crowd.filter (fun e => e.2 != last e.1)).length

/-- The counts return to where they were: when nobody holds any of a crowd, none is alive after two turns. -/
theorem counts_return (crowd : List (Life × Nat)) (kept : ∀ e, e ∈ crowd → keeps e.1 .endsByItself = true)
    (unheld : ∀ e, e ∈ crowd → heldAt e.1 e.2 = false ∧ e.2 < e.1.stages.length) : alive (settled crowd) = 0 := by
  simp only [alive, settled, List.length_eq_zero_iff, List.filter_eq_nil_iff, List.mem_map]
  rintro _ ⟨e, here, rfl⟩
  have all := List.all_eq_true.mp (kept e here) e.2 (List.mem_range.mpr (unheld e here).2)
  simp only [(unheld e here).1, Bool.false_or] at all
  simpa using all

end FerroLean.Bindings.Avalonia.LifetimeRules
