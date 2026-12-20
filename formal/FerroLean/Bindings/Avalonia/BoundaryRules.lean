import FerroLean.Bindings.Avalonia.BoundaryPlaces
import FerroLean.Bindings.Avalonia.BoundaryPlan

/-!
  # FerroLean.Bindings.Avalonia.BoundaryRules

  The mandatory rules of `docs/avalonia-shim-architecture.md` (section 2.1) as tests of the map. What breaks one
  today is named in `debts` with the step that pays it; a boundary that breaks one and is not named, or is named and
  does not break it any more, fails the build. The plan may break none but the proofs it still needs.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryRules
open FerroLean.Bindings.Avalonia.BoundaryMap FerroLean.Bindings.Avalonia.BoundaryPlan
open FerroLean.Bindings.Avalonia.BoundaryPlaces

inductive Rule where
  /-- Rules 3 and 4: one side has the state, and there is no second store. -/
  | oneStore
  /-- Rule 3: nothing bypasses the C ABI. -/
  | throughAbi
  /-- Rule 5: nothing of .NET is kept alive by a strong handle. -/
  | noStrongHandle
  /-- Rule 5: an element costs .NET less than 100 bytes. -/
  | light
  /-- Rule 8: a call has a reason, and that the state is elsewhere is none. -/
  | reasonToCross
  /-- Memory that both sides use without a lock belongs to the UI thread, or is made of atomic words. -/
  | oneThread
  /-- Rule 9: what is shared in place or goes as a set has a law. -/
  | proven
  deriving DecidableEq, Repr

def rules : List Rule := [.oneStore, .throughAbi, .noStrongHandle, .light, .reasonToCross, .oneThread, .proven]

def sharesMemory (b : Boundary) : Bool :=
  b.ways.any (fun w => w == .readInPlace || w == .writeInPlace || w == .changeSet)

def callsAcross (b : Boundary) : Bool := b.ways.any (fun w => w == .call || w == .leafCall || w == .callBack)

/-- The boundaries whose shared memory is atomic words only. -/
def atomicAreas : List Area := [.signals]

def keeps (b : Boundary) : Rule → Bool
  | .oneStore => b.owners.length == 1
  | .throughAbi => b.throughAbi
  | .noStrongHandle => b.alive != .strongHandle
  | .light => b.netBytes < 100
  | .reasonToCross => !(callsAcross b) || (b.reason != .missingState && b.reason != .noCall)
  | .oneThread => !(sharesMemory b) || b.thread == .ui || atomicAreas.contains b.area
  | .proven => !(sharesMemory b) || !(placesOf b.area).laws.isEmpty

def breaches (map : List Boundary) : List (Area × Rule) :=
  map.flatMap (fun b => (rules.filter (fun r => !(keeps b r))).map (fun r => (b.area, r)))

/-- The steps that pay the debts. The first seven are those of the research. -/
inductive Step where
  | writeSlots | changeSets | islands | birthBlocks | columns | quads | atRest | oneStyleEngine | oneStore | handlersAtSender | law
  deriving DecidableEq, Repr

/-- What breaks a rule today. An entry goes when its step is done. -/
def debts : List ((Area × Rule) × Step) := [
  ((.values, .reasonToCross), .writeSlots), ((.values, .proven), .law),
  ((.objectValues, .oneStore), .oneStore), ((.objectValues, .reasonToCross), .oneStore),
  ((.directProperties, .oneStore), .oneStore), ((.directProperties, .reasonToCross), .oneStore),
  ((.styles, .oneStore), .oneStyleEngine), ((.styles, .light), .oneStyleEngine),
  ((.styles, .reasonToCross), .oneStyleEngine),
  ((.classes, .oneStore), .oneStyleEngine), ((.classes, .reasonToCross), .oneStyleEngine),
  ((.tree, .oneStore), .birthBlocks), ((.tree, .reasonToCross), .birthBlocks),
  ((.selection, .oneStore), .oneStore), ((.selection, .reasonToCross), .oneStore),
  ((.nativeEvents, .noStrongHandle), .handlersAtSender),
  ((.layoutResults, .reasonToCross), .columns),
  ((.pixels, .proven), .law),
  ((.peers, .light), .islands), ((.peers, .reasonToCross), .islands),
  ((.startUp, .proven), .law), ((.signals, .proven), .law), ((.commandRing, .proven), .law)]

/-- The shared forms of the plan that have no law yet: they are proven before or with their code. -/
def toProve : List Area :=
  [.values, .changes, .classes, .markup, .tree, .selection, .layoutResults, .peers, .pixels, .startUp, .signals, .commandRing]

/-- Every breach of today is a debt that is named, and every named debt is still there. -/
theorem breaches_are_the_named_debts : breaches today = debts.map (·.1) := by decide

/-- The plan breaks no rule but for the proofs that are still to be written. -/
theorem plan_breaks_no_rule : breaches planned = toProve.map (fun a => (a, Rule.proven)) := by decide

/-- A state has one owner and no strong handle keeps .NET alive in the plan. -/
theorem plan_has_one_store_for_each_state :
    planned.all (fun b => keeps b .oneStore && keeps b .throughAbi && keeps b .noStrongHandle && keeps b .reasonToCross) = true := by
  decide

end FerroLean.Bindings.Avalonia.BoundaryRules
