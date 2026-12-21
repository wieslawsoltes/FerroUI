/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Contract
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Contract

def findChain (tbl : Nat → Option Nat) : List Nat → Option Nat
  | [] => none
  | t :: rest => match tbl t with | some c => some c | none => findChain tbl rest

theorem interface_table_latest_wins_and_subclass_shadows_base
    (tbl : Nat → Option Nat) (sub base cSub cBase : Nat)
    (hs : tbl sub = some cSub) (hb : tbl base = some cBase) :
    findChain tbl [sub, base] = some cSub ∧
    findChain (fun t => if t = sub then none else tbl t) [sub, base] =
      if base = sub then none else some cBase := by
  refine ⟨by simp [findChain, hs], ?_⟩
  by_cases h : base = sub <;> simp [findChain, h, hb]

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Contract
