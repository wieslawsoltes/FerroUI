/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUIServices.RootPart02
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIServices.RootPart02

def dockServiceMods : List String := ["lifecycle", "navigation", "overlays", "threading"]

theorem dock_services_root_exports_four_distinct_subsystems :
    dockServiceMods.length = 4 ∧ dockServiceMods.Nodup := by
  decide

end FerroLean.Src.Dock.FerroDockModelReactiveUIServices.RootPart02
