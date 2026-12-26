import FerroLean.Performance.WorkloadCatalogPart02
import FerroLean.Performance.WorkloadCatalogPart03

/-!
  # FerroLean.Performance.WorkloadRanking

  What is explained, what limits, and in which order to attack: the workloads that lose most come first, and a remedy
  that does not touch the thread that sets the time of any of them is not worth doing now.
-/

namespace FerroLean.Performance.WorkloadRanking
open FerroLean.Performance.WorkloadModel FerroLean.Performance.WorkloadCatalogPart01 FerroLean.Performance.WorkloadCatalogPart02
open FerroLean.Performance.WorkloadCatalogPart03 (grids gridCreateNet gridColumnsNet gridScrollNet)

def all : List Workload := scenes ++ grids ++ rest

/-- The order to attack in: what a user waits for. -/
def attack : List Workload :=
  [wallStartNet, wallStart, patchwork, dashboard, patchworkNet, gridCreateNet, windowStartLoad, gridColumnsNet, gridScrollNet]

/-- Single operations that are parts of those. -/
def partsOfOthers : List Workload := [panels, borderNet, styledNet]

def allRemedies : List Remedy := [.writeSlots, .changeSets, .islands, .birthBlocks, .columns, .quads, .oneStyleEngine, .oneStore, .collectorSize,
  .measureHolds, .shorterRecording, .glyphReplay, .bands, .treeOrder, .start]

/-- Remedies that shorten no thread that limits a workload of the list: not worth doing now. -/
def notNow : List Remedy := allRemedies.filter (fun r => !(attack.any (fun w => helps r w)))

/-- The order is that of what is lost against the best, and every workload that loses something is in it. -/
theorem attack_is_in_the_order_of_the_losses :
    (attack.map lost).Pairwise (· ≥ ·) ∧ all.all (fun w => lost w == 0 || (attack ++ partsOfOthers).any (fun a => a.key == w.key)) = true := by decide

/-- Each remedy that is named for a workload shortens work of the thread that limits it. -/
theorem remedies_work_on_the_limit : all.all (fun w => w.remedies.all (fun r => helps r w)) = true := by decide

/-- The share of the first frame of the wall the model explains: two thirds in Rust, where 0.4 seconds are left for the
    first recording and the first picture, and nine tenths in .NET, where what is left is the start of the process. -/
theorem wall_start_is_explained :
    explained wallStart = some 66 ∧ explained wallStartNet = some 90 := by decide

/-- The collector and the memory it gives out are 43 % of that frame, and more than a quarter of it can be had by a
    setting. Writing values without calls works on less than a tenth. -/
theorem half_of_the_wall_in_net_is_the_collector :
    inPhase wallStartNet .collector * 100 / total wallStartNet.terms wallStartNet.size = 43 ∧
    inPhase wallStartNet .boundary * 100 / total wallStartNet.terms wallStartNet.size = 9 := by decide

/-- What it takes to attach an element with a style and to take it away was not measured since FerroUI has the styles, so
    nothing is said about it. -/
theorem attaching_with_a_style_has_no_time : explained styledNet = none := by decide

/-- The names of the workloads are their own. -/
theorem workloads_are_named_once : (all.map (·.key)).Nodup := by decide

/-- Times that were measured at a size and at four times the size: what the time grew by, in hundredths. -/
structure Growth where
  what : String
  small : Nat
  large : Nat
  /-- How much the instructions grew, in hundredths. -/
  instructions : Nat

def growths : List Growth := [
  ⟨"a tree is started", us 5388, us 28972, 396⟩, ⟨"attached", 7832090, us 5021, 400⟩, ⟨"detached", us 1021, us 11662, 427⟩,
  ⟨"cleared", us 1218, us 7547, 402⟩, ⟨"half of it removed", 6583750, us 3271, 397⟩, ⟨"a class toggled", 1166250, 6669590, 342⟩,
  ⟨"a resource changed", 1027080, 9599580, 399⟩, ⟨"rows of effects leave", 495000, 1976250, 401⟩, ⟨"a list scrolled", 14260, 14230, 100⟩]

def Growth.time (g : Growth) : Nat := g.large * 100 / g.small

/-- The instructions of every step grow no faster than the size (4.6 is the limit of the gate), but the time of all
    that walk a tree grows faster. That the larger tree does not fit the caches is supposed, not measured. -/
theorem steps_are_linear_and_memory_is_not :
    growths.all (fun g => decide (g.instructions ≤ 460)) = true ∧
    (growths.filter (fun g => decide (g.time > 460))).map (·.what) =
      ["a tree is started", "attached", "detached", "cleared", "half of it removed", "a class toggled", "a resource changed"] := by decide

end FerroLean.Performance.WorkloadRanking
