/-!
  # FerroLean.Src.Dock.FerroDock.ReactiveUIModelPart02
-/

namespace FerroLean.Src.Dock.FerroDock.ReactiveUIModelPart02

def dockRxNamespaces : List String :=
  ["FerroDock.Model.ReactiveUI", "FerroDock.Model.ReactiveUI.Controls", "FerroDock.Model.ReactiveUI.Core"]

theorem reactive_dock_ferro_assembly_three_distinct_namespaces :
    dockRxNamespaces.length = 3 ∧ dockRxNamespaces.Nodup := by
  decide

end FerroLean.Src.Dock.FerroDock.ReactiveUIModelPart02
