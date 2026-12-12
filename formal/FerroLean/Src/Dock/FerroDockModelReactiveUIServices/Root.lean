/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUIServices.Root
-/

namespace FerroLean.Dock.ServicesRoot

def dockServiceMods : List String := ["lifecycle", "navigation", "overlays", "threading"]

theorem dock_services_root_exports_four_distinct_subsystems :
    dockServiceMods.length = 4 ∧ dockServiceMods.Nodup := by
  decide

end FerroLean.Dock.ServicesRoot
