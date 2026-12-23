/-!
  # FerroLean.Src.FerroUIRemoteProtocol.Input
-/

namespace FerroLean.Src.FerroUIRemoteProtocol.Input

def fromPhysCode (v : Int) : Option Nat :=
  if 0 ≤ v ∧ v ≤ 164 then some v.toNat else none

theorem remote_physical_key_bijection_0_to_164 (v : Int) (k : Nat) (hk : k ≤ 164) :
    fromPhysCode (k : Int) = some k ∧
    ((fromPhysCode v).isSome = true ↔ 0 ≤ v ∧ v ≤ 164) := by
  unfold fromPhysCode
  refine ⟨?_, ?_⟩
  · have h : (0 : Int) ≤ (k : Int) ∧ (k : Int) ≤ 164 := by omega
    simp [h]
  · by_cases h : 0 ≤ v ∧ v ≤ 164 <;> simp [h]

end FerroLean.Src.FerroUIRemoteProtocol.Input
