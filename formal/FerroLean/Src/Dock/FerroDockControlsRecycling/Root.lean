/-!
  # FerroLean.Src.Dock.FerroDockControlsRecycling.Root
-/

namespace FerroLean.Src.Dock.FerroDockControlsRecycling.Root

-- 9. src/Dock/FerroDock.Controls.Recycling (`control_recycling.rs:L145-172`)
def selectRecyclingKey (useId : Bool) (idHasNonWs : Bool) : Bool :=
  useId && idHasNonWs

theorem dock_recycling_key_requires_non_whitespace_id (useId nonWs : Bool) :
    selectRecyclingKey useId nonWs = true ↔ useId = true ∧ nonWs = true := by
  cases useId <;> cases nonWs <;> decide

end FerroLean.Src.Dock.FerroDockControlsRecycling.Root
