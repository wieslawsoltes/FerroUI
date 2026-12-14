import FerroLean.Registry.ControlsAndThemesPart1
import FerroLean.Registry.ControlsAndThemesPart2
import FerroLean.Registry.ControlsAndThemesPart3
import FerroLean.Registry.CoreFrameworkPart1
import FerroLean.Registry.CoreFrameworkPart2
import FerroLean.Registry.CoreFrameworkPart3
import FerroLean.Registry.CoreFrameworkPart4
import FerroLean.Registry.CoreFrameworkPart5
import FerroLean.Registry.DataReactiveDi
import FerroLean.Registry.DesignerAndDevTools
import FerroLean.Registry.DockAndGrid
import FerroLean.Registry.GraphicsAndGpu
import FerroLean.Registry.MarkupAndReload
import FerroLean.Registry.MediaAndCamera
import FerroLean.Registry.Phase10ToolsAndBindings
import FerroLean.Registry.Phase8S5aCoreFramework
import FerroLean.Registry.Phase8S5aMarkupAndReload
import FerroLean.Registry.Phase8S5aTextAndEdit
import FerroLean.Registry.Phase8S5bControlsAndThemesPart1
import FerroLean.Registry.Phase8S5bControlsAndThemesPart2
import FerroLean.Registry.Phase8S6aGraphicsAndGpu
import FerroLean.Registry.Phase8S6aMediaAndCamera
import FerroLean.Registry.Phase8S6aPlatformOsPart1
import FerroLean.Registry.Phase8S6aPlatformOsPart2
import FerroLean.Registry.Phase8S6bDataReactiveDiPart1
import FerroLean.Registry.Phase8S6bDataReactiveDiPart2
import FerroLean.Registry.Phase8S6bDockAndGridPart1
import FerroLean.Registry.Phase8S6bDockAndGridPart2
import FerroLean.Registry.Phase8S7aControlsAndThemesPart1
import FerroLean.Registry.Phase8S7aControlsAndThemesPart2
import FerroLean.Registry.Phase8S7aDesignerAndDevToolsPart1
import FerroLean.Registry.Phase8S7aDesignerAndDevToolsPart2
import FerroLean.Registry.Phase8S7bControlsAndThemesPart1
import FerroLean.Registry.Phase8S7bControlsAndThemesPart2
import FerroLean.Registry.Phase8S7bControlsAndThemesPart3
import FerroLean.Registry.Phase9P9Part01
import FerroLean.Registry.Phase9P9Part02
import FerroLean.Registry.Phase9P9Part03
import FerroLean.Registry.Phase9P9Part04
import FerroLean.Registry.Phase9P9Part05
import FerroLean.Registry.Phase9P9Part06
import FerroLean.Registry.Phase9P9Part07
import FerroLean.Registry.Phase9P9Part08
import FerroLean.Registry.Phase9P9Part09
import FerroLean.Registry.Phase9P9Part10
import FerroLean.Registry.Phase9P9Part11
import FerroLean.Registry.Phase9P9Part12
import FerroLean.Registry.Phase9P9Part13
import FerroLean.Registry.Phase9P9Part14
import FerroLean.Registry.Phase9P9Part15
import FerroLean.Registry.Phase9P9Part16
import FerroLean.Registry.Phase9P9Part17
import FerroLean.Registry.Phase9P9Part18
import FerroLean.Registry.Phase9P9Part19
import FerroLean.Registry.Phase9P9Part20
import FerroLean.Registry.Phase9P9Part21
import FerroLean.Registry.Phase9P9Part22
import FerroLean.Registry.Phase9P9Part23
import FerroLean.Registry.Phase9P9Part24
import FerroLean.Registry.Phase9P9Part25
import FerroLean.Registry.Phase9P9Part26
import FerroLean.Registry.Phase9P9Part27
import FerroLean.Registry.Phase9P9Part28
import FerroLean.Registry.Phase9P9Part29
import FerroLean.Registry.Phase9P9Part30
import FerroLean.Registry.Phase9P9Part31
import FerroLean.Registry.Phase9P9Part32
import FerroLean.Registry.Phase9P9Part33
import FerroLean.Registry.Phase9P9Part34
import FerroLean.Registry.PlatformOs
import FerroLean.Registry.TextAndEdit
import FerroLean.Registry.Phase11UpstreamAndBindings
import FerroLean.Registry.Phase11ApiInterconnectedPerf
import FerroLean.Registry.Phase13LayoutStyleRenderingMemory
import FerroLean.Registry.Phase14DeepFixesAndHeavyRope
import FerroLean.Registry.Phase16HeadlessStack
import FerroLean.Registry.Phase17ShownCapture
import FerroLean.Registry.Phase18Ieee754DeepBackends
import FerroLean.Registry.Phase19MacosMetalLiveResize
import FerroLean.Registry.Phase19CargoFerro
import FerroLean.Registry.Phase17SubscriptionGuards

namespace FerroLean.Registry

def allLaws : List LawEntry := List.flatten [
  lawsControlsAndThemesPart1,
  lawsControlsAndThemesPart2,
  lawsControlsAndThemesPart3,
  lawsCoreFrameworkPart1,
  lawsCoreFrameworkPart2,
  lawsCoreFrameworkPart3,
  lawsCoreFrameworkPart4,
  lawsCoreFrameworkPart5,
  lawsDataReactiveDi,
  lawsDesignerAndDevTools,
  lawsDockAndGrid,
  lawsGraphicsAndGpu,
  lawsMarkupAndReload,
  lawsMediaAndCamera,
  lawsPhase10ToolsAndBindings,
  lawsPhase8S5aCoreFramework,
  lawsPhase8S5aMarkupAndReload,
  lawsPhase8S5aTextAndEdit,
  lawsPhase8S5bControlsAndThemesPart1,
  lawsPhase8S5bControlsAndThemesPart2,
  lawsPhase8S6aGraphicsAndGpu,
  lawsPhase8S6aMediaAndCamera,
  lawsPhase8S6aPlatformOsPart1,
  lawsPhase8S6aPlatformOsPart2,
  lawsPhase8S6bDataReactiveDiPart1,
  lawsPhase8S6bDataReactiveDiPart2,
  lawsPhase8S6bDockAndGridPart1,
  lawsPhase8S6bDockAndGridPart2,
  lawsPhase8S7aControlsAndThemesPart1,
  lawsPhase8S7aControlsAndThemesPart2,
  lawsPhase8S7aDesignerAndDevToolsPart1,
  lawsPhase8S7aDesignerAndDevToolsPart2,
  lawsPhase8S7bControlsAndThemesPart1,
  lawsPhase8S7bControlsAndThemesPart2,
  lawsPhase8S7bControlsAndThemesPart3,
  lawsPhase9P9Part01,
  lawsPhase9P9Part02,
  lawsPhase9P9Part03,
  lawsPhase9P9Part04,
  lawsPhase9P9Part05,
  lawsPhase9P9Part06,
  lawsPhase9P9Part07,
  lawsPhase9P9Part08,
  lawsPhase9P9Part09,
  lawsPhase9P9Part10,
  lawsPhase9P9Part11,
  lawsPhase9P9Part12,
  lawsPhase9P9Part13,
  lawsPhase9P9Part14,
  lawsPhase9P9Part15,
  lawsPhase9P9Part16,
  lawsPhase9P9Part17,
  lawsPhase9P9Part18,
  lawsPhase9P9Part19,
  lawsPhase9P9Part20,
  lawsPhase9P9Part21,
  lawsPhase9P9Part22,
  lawsPhase9P9Part23,
  lawsPhase9P9Part24,
  lawsPhase9P9Part25,
  lawsPhase9P9Part26,
  lawsPhase9P9Part27,
  lawsPhase9P9Part28,
  lawsPhase9P9Part29,
  lawsPhase9P9Part30,
  lawsPhase9P9Part31,
  lawsPhase9P9Part32,
  lawsPhase9P9Part33,
  lawsPhase9P9Part34,
  lawsPlatformOs,
  lawsTextAndEdit,
  lawsPhase11UpstreamAndBindings,
  lawsPhase11ApiInterconnectedPerf,
  lawsPhase13LayoutStyleRenderingMemory,
  lawsPhase14DeepFixesAndHeavyRope,
  lawsPhase16HeadlessStack,
  lawsPhase17ShownCapture,
  lawsPhase18Ieee754DeepBackends,
  lawsPhase19MacosMetalLiveResize,
  lawsPhase19CargoFerro,
  lawsPhase17SubscriptionGuards
]

end FerroLean.Registry
