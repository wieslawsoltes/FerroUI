/-!
  # FerroLean.Src.Dock.FerroDockControlsRecyclingModel.Root
-/

namespace FerroLean.Src.Dock.FerroDockControlsRecyclingModel.Root

-- 10. src/Dock/FerroDock.Controls.Recycling.Model (`i_control_recycling.rs:L8-37`)
def addrEq (a b : Nat) : Bool := a == b

theorem dock_recycling_model_addr_eq_equiv (a b c : Nat) :
    addrEq a a = true ∧
    (addrEq a b = true → addrEq b a = true) ∧
    (addrEq a b = true → addrEq b c = true → addrEq a c = true) := by
  unfold addrEq
  refine ⟨by simp, ?_, ?_⟩ <;> simp_all

end FerroLean.Src.Dock.FerroDockControlsRecyclingModel.Root
