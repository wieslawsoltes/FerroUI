/-!
  # FerroLean.Src.Dock.FerroDockControlsRecyclingModelFerro.Root
-/

namespace FerroLean.Src.Dock.FerroDockControlsRecyclingModelFerro.Root

-- 11. src/Dock/FerroDock.Controls.Recycling.Model.Ferro (`contract_metadata.rs:L14-28`)
def bridgeOption {α β : Type} (f : α → β) : Option α → Option β
  | none => none
  | some x => some (f x)

theorem dock_recycling_ferro_bridge_preserves_option {α β : Type} (f : α → β) (x : Option α) :
    (bridgeOption f x).isSome = x.isSome := by
  cases x <;> rfl

end FerroLean.Src.Dock.FerroDockControlsRecyclingModelFerro.Root
