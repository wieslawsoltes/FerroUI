import FerroLean.Core.LawEntry
import FerroLean.Registry.Api
import FerroLean.Registry.Catalogs
import FerroLean.Registry.ControlsAndThemesPart01
import FerroLean.Registry.ControlsAndThemesPart02
import FerroLean.Registry.ControlsAndThemesPart03
import FerroLean.Registry.ControlsAndThemesPart04
import FerroLean.Registry.ControlsAndThemesPart05
import FerroLean.Registry.ControlsAndThemesPart06
import FerroLean.Registry.ControlsAndThemesPart07
import FerroLean.Registry.ControlsAndThemesPart08
import FerroLean.Registry.ControlsAndThemesPart09
import FerroLean.Registry.ControlsAndThemesPart10
import FerroLean.Registry.ControlsAndThemesPart11
import FerroLean.Registry.ControlsAndThemesPart12
import FerroLean.Registry.CoreFrameworkPart01
import FerroLean.Registry.CoreFrameworkPart02
import FerroLean.Registry.CoreFrameworkPart03
import FerroLean.Registry.CoreFrameworkPart04
import FerroLean.Registry.CoreFrameworkPart05
import FerroLean.Registry.CoreFrameworkPart06
import FerroLean.Registry.DataReactiveDiPart01
import FerroLean.Registry.DataReactiveDiPart02
import FerroLean.Registry.DataReactiveDiPart03
import FerroLean.Registry.DataReactiveDiPart04
import FerroLean.Registry.DataReactiveDiPart05
import FerroLean.Registry.DesignerAndDevToolsPart01
import FerroLean.Registry.DesignerAndDevToolsPart02
import FerroLean.Registry.DesignerAndDevToolsPart03
import FerroLean.Registry.DesignerAndDevToolsPart04
import FerroLean.Registry.DockAndGridPart01
import FerroLean.Registry.DockAndGridPart02
import FerroLean.Registry.DockAndGridPart03
import FerroLean.Registry.GraphicsAndGpuPart01
import FerroLean.Registry.GraphicsAndGpuPart02
import FerroLean.Registry.GraphicsAndGpuPart03
import FerroLean.Registry.GraphicsAndGpuPart04
import FerroLean.Registry.GraphicsAndGpuPart05
import FerroLean.Registry.Interconnected
import FerroLean.Registry.MarkupAndReloadPart01
import FerroLean.Registry.MarkupAndReloadPart02
import FerroLean.Registry.MediaAndCamera
import FerroLean.Registry.Performance
import FerroLean.Registry.PlatformOsPart01
import FerroLean.Registry.PlatformOsPart02
import FerroLean.Registry.PlatformOsPart03
import FerroLean.Registry.PlatformOsPart04
import FerroLean.Registry.PlatformOsPart05
import FerroLean.Registry.TextAndEditPart01
import FerroLean.Registry.TextAndEditPart02
import FerroLean.Registry.TextAndEditPart03
import FerroLean.Registry.TextAndEditPart04
import FerroLean.Registry.TextAndEditPart05
import FerroLean.Registry.TextAndEditPart06
import FerroLean.Registry.Tooling

namespace FerroLean.Registry
open FerroLean.Core.LawEntry

def allLaws : List LawEntry := List.flatten [
  Api.laws,
  Catalogs.laws,
  ControlsAndThemesPart01.laws,
  ControlsAndThemesPart02.laws,
  ControlsAndThemesPart03.laws,
  ControlsAndThemesPart04.laws,
  ControlsAndThemesPart05.laws,
  ControlsAndThemesPart06.laws,
  ControlsAndThemesPart07.laws,
  ControlsAndThemesPart08.laws,
  ControlsAndThemesPart09.laws,
  ControlsAndThemesPart10.laws,
  ControlsAndThemesPart11.laws,
  ControlsAndThemesPart12.laws,
  CoreFrameworkPart01.laws,
  CoreFrameworkPart02.laws,
  CoreFrameworkPart03.laws,
  CoreFrameworkPart04.laws,
  CoreFrameworkPart05.laws,
  CoreFrameworkPart06.laws,
  DataReactiveDiPart01.laws,
  DataReactiveDiPart02.laws,
  DataReactiveDiPart03.laws,
  DataReactiveDiPart04.laws,
  DataReactiveDiPart05.laws,
  DesignerAndDevToolsPart01.laws,
  DesignerAndDevToolsPart02.laws,
  DesignerAndDevToolsPart03.laws,
  DesignerAndDevToolsPart04.laws,
  DockAndGridPart01.laws,
  DockAndGridPart02.laws,
  DockAndGridPart03.laws,
  GraphicsAndGpuPart01.laws,
  GraphicsAndGpuPart02.laws,
  GraphicsAndGpuPart03.laws,
  GraphicsAndGpuPart04.laws,
  GraphicsAndGpuPart05.laws,
  Interconnected.laws,
  MarkupAndReloadPart01.laws,
  MarkupAndReloadPart02.laws,
  MediaAndCamera.laws,
  Performance.laws,
  PlatformOsPart01.laws,
  PlatformOsPart02.laws,
  PlatformOsPart03.laws,
  PlatformOsPart04.laws,
  PlatformOsPart05.laws,
  TextAndEditPart01.laws,
  TextAndEditPart02.laws,
  TextAndEditPart03.laws,
  TextAndEditPart04.laws,
  TextAndEditPart05.laws,
  TextAndEditPart06.laws,
  Tooling.laws
]

end FerroLean.Registry
