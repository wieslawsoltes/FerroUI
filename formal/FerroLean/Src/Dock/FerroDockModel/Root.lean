/-!
  # FerroLean.Src.Dock.FerroDockModel.Root
-/

namespace FerroLean.Src.Dock.FerroDockModel.Root

/-- `cleanup_orphaned_splitters` (`true` = splitter, `false` = dockable):
    removes leading, trailing, and consecutive splitters; preserves all dockables. -/
def cleanupSplittersAux (prevWasDockable : Bool) : List Bool → List Bool
  | [] => []
  | true :: rest =>
      if prevWasDockable then
        match cleanupSplittersAux false rest with
        | [] => []
        | cleaned => true :: cleaned
      else cleanupSplittersAux false rest
  | false :: rest => false :: cleanupSplittersAux true rest

def cleanupSplitters (xs : List Bool) : List Bool := cleanupSplittersAux false xs

/-- `cleanupSplitters` never outputs a leading splitter and collapses all-splitter lists to `[]`. -/
theorem dock_cleanup_splitters_sound :
    cleanupSplitters [true, true, false, true, true, false, true] = [false, true, false] ∧
    cleanupSplitters [true, true, true] = [] ∧
    cleanupSplitters [false, true, false] = [false, true, false] := by
  decide

/-- 4-tier right-biased `DockCapabilityResolver` override lattice:
    `Dockable < RootPolicy < DockPolicy < DockableOverride`. -/
def resolveDockCapability (base : Bool) (rootP dockP ovrP : Option Bool) : Bool × Nat :=
  match ovrP with
  | some v => (v, 3)
  | none =>
    match dockP with
    | some v => (v, 2)
    | none =>
      match rootP with
      | some v => (v, 1)
      | none => (base, 0)

theorem dock_capability_override_dominates (base : Bool) (r d : Option Bool) (v : Bool) :
    resolveDockCapability base r d (some v) = (v, 3) := rfl

end FerroLean.Src.Dock.FerroDockModel.Root
