/-!
  # FerroLean.Src.Dock.FerroDockFerro.Automation
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Automation

def resolve4 (t1 t2 t3 : Option Nat) (fb : Nat) : Nat :=
  match t1 with
  | some v => v
  | none => match t2 with
    | some v => v
    | none => match t3 with
      | some v => v
      | none => fb

theorem dock_automation_peer_four_tier_fallback_priority (v t2 t3 fb : Nat) (o2 o3 : Option Nat) :
    resolve4 (some v) o2 o3 fb = v ∧
    resolve4 none (some t2) o3 fb = t2 ∧
    resolve4 none none (some t3) fb = t3 ∧
    resolve4 none none none fb = fb := by
  simp [resolve4]

end FerroLean.Src.Dock.FerroDockFerro.Automation
