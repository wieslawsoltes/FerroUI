/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.Root
-/

namespace FerroLean.Dock.ServicesFerroRoot

def svcAssembly : String := "FerroDock.Model.ReactiveUI.Services.Ferro"
def svcCtrlNs : String := "FerroDock.Model.ReactiveUI.Services.Ferro.Controls"

theorem dock_services_ferro_assembly_namespace_mapping :
    svcCtrlNs = svcAssembly ++ ".Controls" ∧ svcAssembly.isEmpty = false := by
  decide

end FerroLean.Dock.ServicesFerroRoot
