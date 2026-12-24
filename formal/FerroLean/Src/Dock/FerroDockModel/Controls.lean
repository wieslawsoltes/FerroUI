/-!
  # FerroLean.Src.Dock.FerroDockModel.Controls
-/

namespace FerroLean.Src.Dock.FerroDockModel.Controls

def rootChannels : List String := ["left", "right", "top", "bottom", "hidden"]

theorem iroot_dock_addr_eq_equivalence_and_five_channels (a b c : Nat) :
    rootChannels.length = 5 ∧ rootChannels.Nodup ∧
    (a = a) ∧ (a = b → b = a) ∧ (a = b → b = c → a = c) := by
  exact ⟨by decide, by decide, rfl, Eq.symm, Eq.trans⟩

end FerroLean.Src.Dock.FerroDockModel.Controls
