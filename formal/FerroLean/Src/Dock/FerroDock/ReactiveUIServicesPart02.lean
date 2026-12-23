/-!
  # FerroLean.Src.Dock.FerroDock.ReactiveUIServicesPart02
-/

namespace FerroLean.Src.Dock.FerroDock.ReactiveUIServicesPart02

def svcAssembly : String := "FerroDock.Model.ReactiveUI.Services.Ferro"
def svcCtrlNs : String := "FerroDock.Model.ReactiveUI.Services.Ferro.Controls"

theorem dock_services_ferro_assembly_namespace_mapping :
    svcCtrlNs = svcAssembly ++ ".Controls" ∧ svcAssembly.isEmpty = false := by
  decide

end FerroLean.Src.Dock.FerroDock.ReactiveUIServicesPart02
