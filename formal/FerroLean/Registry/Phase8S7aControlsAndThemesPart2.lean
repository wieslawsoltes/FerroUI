import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S7aControlsAndThemesPart2 : List LawEntry := [
  { theoremName := "FerroLean.FerroRibbonCore.Collections.observable_collection_grown_capacity_bounds_and_monotone"
    subsystem   := "FerroRibbon ObservableCollection"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/collections/observable_collection.rs"
    sourceLines := "L232-L235"
    summary     := "ObservableCollection::grown_capacity satisfies required <= grown, respects CLR max cap when required <= MAX, and never shrinks." }
]

end FerroLean.Registry
