import FerroLean.Bindings.DotNet.BoundaryPage
import FerroLean.Performance.WorkloadPage
import FerroLean.Src.FerroUIBase.StyleHandlerCases
import FerroLean.Src.FerroUIBase.ValueStoreCoercionAndInheritance
import FerroLean.Src.FerroUIView.KeyedReconcilerAndOwnerElision
import FerroLean.Src.FerroUIBase.RoutedEventReentrancy
import FerroLean.Src.FerroUICompositor.CompositorDamageAndCulling
import FerroLean.Src.FerroUIGeometry.AabbAndPixelSnapping
import FerroLean.Src.FerroUIBase.LayoutIdleRelease
import FerroLean.Src.FerroUIPlatformCore.RestingAndFramePacing
import FerroLean.Src.FerroUISystem.ExecutorRepollProtocol
import FerroLean.Src.FerroUIPlatformCore.DispatcherPriorityAtomicity
import FerroLean.Src.FerroUIView.AsyncDataStaleImmunity
import FerroLean.Src.FerroUIEditCore.RopeCrlfAndArenaAnchors
import FerroLean.Src.FerroUIView.RootPart01
import FerroLean.Src.FerroUIAutomation
import FerroLean.Src.FerroUIVerified

/-!
  # FerroLean Conformance Vector Exporter (`ExportConformance.lean`)

  Evaluates kernel-verified executable Lean 4 specifications across all 7 audited
  high-risk FerroUI subsystems and emits deterministic JSON fixtures to stdout
  (or `conformance_vectors.json` when `--write <path>` is passed).

  Replayed directly by live Rust `cargo test` conformance tests in:
  - `src/FerroUI.Base/lean_formal_tests.rs`
  - `src/FerroUI.View/lean_formal_tests.rs`
  - `src/FerroUI.Edit.Core/utils/rope.rs` / `lean_formal_tests.rs`
-/

open FerroLean.Src.FerroUIBase.ValueStoreCoercionAndInheritance
open FerroLean.Src.FerroUIView.KeyedReconcilerAndOwnerElision
open FerroLean.Src.FerroUIBase.RoutedEventReentrancy
open FerroLean.Src.FerroUICompositor.CompositorDamageAndCulling
open FerroLean.Src.FerroUIGeometry.AabbAndPixelSnapping
open FerroLean.Src.FerroUIBase.LayoutIdleRelease
open FerroLean.Src.FerroUIPlatformCore.RestingAndFramePacing
open FerroLean.Src.FerroUISystem.ExecutorRepollProtocol
open FerroLean.Src.FerroUIPlatformCore.DispatcherPriorityAtomicity
open FerroLean.Src.FerroUIView.AsyncDataStaleImmunity
open FerroLean.Src.FerroUIEditCore.RopeCrlfAndArenaAnchors

private def boolJson (b : Bool) : String := if b then "true" else "false"
private def natListJson (xs : List Nat) : String :=
  "[" ++ String.intercalate ", " (xs.map toString) ++ "]"

private def rectJson (r : IRect) : String :=
  s!"\{\"l\": {r.l}, \"t\": {r.t}, \"r\": {r.r}, \"b\": {r.b}}"

private def formatJson : String := Id.run do
  -- 1. ValueStore coercion & inheritance vectors
  let clampCoerce (x : Int) : Int := min 100 (max 0 x)
  let initSlot : CoercedSlot Int := ⟨0, 0, 3, false, 0⟩
  let s1 := setAndRaiseCoerced clampCoerce initSlot 150 0 false
  let s2 := setAndRaiseCoerced clampCoerce s1 250 0 false
  let st0 : StoreState Int := ⟨[⟨3, 50⟩], ⟨50, 50, 3, false, 0⟩⟩
  let stCur := setCurrentValue clampCoerce st0 75
  let stHi := pushHigherFrame clampCoerce stCur ⟨0, 90⟩
  let inhTree := InheritTree.node 1 false false [InheritTree.node 2 false false [InheritTree.node 3 true false []]]
  let inhDelivered := collectPruned inhTree

  -- 2. Keyed reconciler & static owner elision vectors
  let dupRec := reconcileFor [⟨1, 10, 100⟩] [⟨1, 10, 200⟩, ⟨1, 20, 201⟩]
  let lisInputs : List (List Nat) := [[3, 1, 2], [2, 0, 1], [0, 1, 2], [3, 2, 1, 0], [1, 4, 2, 5, 3]]
  let lisRows := lisInputs.map fun xs =>
    let lis := FerroLean.Src.FerroUIView.RootPart01.lisValues xs
    let moves := xs.length - lis.length
    s!"      \{\"places\": {natListJson xs}, \"lisLen\": {lis.length}, \"moves\": {moves}}"
  let staticEl : ElementNode := ⟨1, 0, 0, 0, false, []⟩
  let handlerEl : ElementNode := ⟨2, 1, 0, 0, false, []⟩
  let mountEl : ElementNode := ⟨3, 0, 1, 0, false, []⟩
  let dynEl : ElementNode := ⟨4, 0, 0, 1, false, []⟩
  let hotEl : ElementNode := ⟨5, 0, 0, 0, true, []⟩

  -- 3. Routed event re-entrancy vectors
  let dirEvs := dispatchPhase .direct (fun _ => false) [⟨1, none, true, false, false, false⟩, ⟨2, none, true, false, false, false⟩]
  let hetEvs := dispatchPhase .bubble (fun hid => hid == 10)
    [⟨1, some 10, false, false, true, false⟩,
     ⟨1, some 20, false, false, true, false⟩,
     ⟨1, some 30, false, false, true, true⟩]
  let hetHandlers := hetEvs.filterMap fun ev => match ev with
    | .handlerCalled _ hid => some hid
    | .classRaised _ => none
  let restoredMatch := matchHandlerWithStrategy .tunnel .bubble ⟨2, some 99, false, false, true, false⟩ true

  -- 4. Compositor damage collapse, 64-item chunking, NaN, outward snap vectors
  let nineRects : List IRect := (List.range 9).map fun (i : Nat) =>
    let x : Int := Int.ofNat i * 10
    ⟨x, x, x + 5, x + 5⟩
  let collapsed9 := collapseDamage 8 nineRects
  let collapsed8 := collapseDamage 8 (nineRects.take 8)
  let chunkLens : List Nat := [1, 63, 64, 65, 127, 128, 130]
  let chunkRows := chunkLens.map fun n =>
    let cnt := chunkCount n
    let lastEnd := chunkRangeEnd (cnt - 1) n
    s!"      \{\"totalLen\": {n}, \"chunkCount\": {cnt}, \"lastChunkStart\": {(cnt - 1) * CULL_CHUNK_SIZE}, \"lastChunkEnd\": {lastEnd}}"
  let (nanMn, nanMx) := aabbAggregateFixed [.finite 10, .nan, .finite 20]
  let nanWellOrdered := rectWellOrdered nanMn nanMn nanMx nanMx
  let snapCases : List (Int × Int) := [(-8, -2), (-15, 15), (0, 10), (12, 58)]
  let snapRows := snapCases.map fun (l, r) =>
    s!"      \{\"leftTenths\": {l}, \"rightTenths\": {r}, \"floorLeft\": {floorTenths l}, \"ceilRight\": {ceilTenths r}}"

  -- 5. Layout queues & idle release vectors
  let restingInit : RestingState := ⟨0, false, 0, false, 0⟩
  let restingAfter := runRestingTrace restingInit
    [.burstEnd (20 * 1024 * 1024), .framePreempt, .runIdleJob 0, .frameFinishedIdle, .runIdleJob 0]

  -- 6. Dispatcher lost-wake & use_future stale-completion vectors
  let execAfter := runExecTrace ⟨false, false, false, false⟩
    [.wake, .dispatchScheduledPoll, .wake, .dispatchScheduledPoll, .finishPollPending]
  let ufAfter := runUseFuture ⟨0, true, none, .pending, none⟩
    [.triggerNewDeps, .triggerNewDeps, .completeReady 2 200, .completeReady 1 100]
  let ufReadyVal := match ufAfter.state with
    | .ready v => v
    | _ => 0

  -- 7. UTF-16 rope CRLF boundary monoid & lazy-vs-eager anchor vectors
  let crlfCases : List (List Nat × List Nat) :=
    [([13], [10]), ([65, 13], [10, 66]), ([13, 13], [10, 10]), ([10], [13]), ([65, 66], [67, 68])]
  let crlfRows := crlfCases.map fun (a, b) =>
    let joined := joinMetrics (scanMetrics a) (scanMetrics b)
    let full := scanMetrics (a ++ b)
    s!"      \{\"left\": {natListJson a}, \"right\": {natListJson b}, \"len\": {joined.len}, \"breaks\": {joined.breaks}, \"matchesFull\": {boolJson (joined == full)}}"
  let anchorCases : List (Nat × Nat × Nat × Bool × Nat) :=
    [(5, 0, 3, false, 5), (5, 0, 3, true, 5), (5, 4, 2, false, 7), (5, 4, 2, true, 7), (5, 4, 2, false, 12), (5, 4, 2, false, 2)]
  let anchorRows := anchorCases.map fun (st, rem, ins, afterAff, off) =>
    let aff := if afterAff then AnchorAffinity.afterInsertion else AnchorAffinity.beforeInsertion
    let lo := lazyAnchorOffset st rem ins aff off
    let eo := eagerOffset st rem ins aff off
    s!"      \{\"start\": {st}, \"rem\": {rem}, \"ins\": {ins}, \"after\": {boolJson afterAff}, \"offset\": {off}, \"newOffset\": {lo}, \"matchesEager\": {boolJson (lo == eo)}}"

  -- 8. FerroUI.Automation W3C WebDriver 1/2, Appium 2/3 & OS Drivers conformance vectors
  let autoW3cErrCnt := FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors.allW3cErrorCodes.length
  let autoExecCnt := FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol.allExecuteExtensions.length
  let autoLocCnt := FerroLean.Src.FerroUIAutomation.AppiumLocatorsAndXml.allLocatorStrategies.length
  let autoTransCnt := FerroLean.Src.FerroUIAutomation.TransportDrivers.allTransportDrivers.length
  let autoOsCnt := FerroLean.Src.FerroUIAutomation.OsDriverCoreAndDesktop.allOsBackends.length
  let autoStdChecks := FerroLean.Src.FerroUIAutomation.SessionScriptAndStandardsCatalog.allAutomationStandardChecks
  let autoScriptCnt := FerroLean.Src.FerroUIAutomation.SessionScriptAndStandardsCatalog.allScriptActions.length
  let autoAllComplete := autoStdChecks.all FerroLean.Src.FerroUIAutomation.SessionScriptAndStandardsCatalog.StandardRequirement.isComplete
  let autoWin32Mid := FerroLean.Src.FerroUIAutomation.OsDriverCoreAndDesktop.win32NormalizeAbs 960 0 1920
  let autoCdpAll := FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.cdpModifiersMask true true true true
  let autoAndroidOk := FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.androidBoundsCenter 40 80 160 240
  let autoAndroidInv := FerroLean.Src.FerroUIAutomation.OsDriversBrowserAndMobile.androidBoundsCenter 200 100 50 120

  -- 9. FerroUI.Verified opt-in layout invariants, convergence, focus routing, state machines & bindings
  let vStackRects := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.stackArrangeRects false 8 120 [30, 40, 50]
  let vDockRects := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.dockArrangeRects
    ⟨0, 0, 400, 300⟩ true [(.top, 400, 40), (.left, 100, 260), (.bottom, 300, 30), (.right, 80, 230), (.left, 10, 10)]
  let vGridOk := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.rectDisjointBool
    (FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.gridCellRect [50, 60] [100, 120] 0 0 1 1)
    (FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.gridCellRect [50, 60] [100, 120] 0 1 1 1)
  let vWrapRects := FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02.wrapArrangeLines 4 6 [[(40, 20), (50, 30)], [(60, 25)]]
  let vAcyclic := FerroLean.Src.FerroUIVerified.LayoutConvergence.runConvergence (fun _ => 0) ⟨3, 2, 0, 10, 0⟩
  let vDescent := FerroLean.Src.FerroUIVerified.LayoutConvergence.runConvergence (fun n => n - 1) ⟨2, 1, 0, 10, 0⟩
  let vCyclic := FerroLean.Src.FerroUIVerified.LayoutConvergence.runConvergence (fun _ => 1) ⟨1, 0, 0, 10, 0⟩
  let vCycFwd := (FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.tabStepIndex .cycle true 4 (some 3)).getD 999
  let vCycBwd := (FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.tabStepIndex .cycle false 4 (some 0)).getD 999
  let vContEnd := (FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.tabStepIndex .contained true 4 (some 3)).isNone
  let vImeBlocked := FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.routeKeyEvent [⟨1, 9, 0⟩] ⟨true, 9, 0, false, false, true⟩ == .imeProcessed
  let vModAlt := FerroLean.Src.FerroUIVerified.FocusKeyboardRouting.remapProGpuModifiers 1
  let vSmCount := FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.allVerifiedStateMachines.length
  let vSmWf := FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.allVerifiedStateMachines.all
    FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.isWellFormedSpec
  let vModalTrap := FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.modalFocusTrapActive
    (FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.runTrace
      FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.modalDialogSpec "Closed" ["BeginOpen", "Opened"])
  let vWizardEnd := FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01.runTrace
    FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02.wizardFlowSpec "Welcome" ["Next", "Next", "Apply", "ApplySucceeded"]

  return "{\n" ++
    "  \"suite\": \"FerroLean\",\n" ++
    "  \"schemaVersion\": 1,\n" ++
    "  \"valueStoreCoercion\": {\n" ++
    s!"    \"equalCoercedFirstNotifs\": {s1.notifications},\n" ++
    s!"    \"equalCoercedSecondNotifs\": {s2.notifications},\n" ++
    s!"    \"equalCoercedEffective\": {s2.effectiveVal},\n" ++
    s!"    \"setCurrentPreservesFrameCount\": {stCur.frames.length},\n" ++
    s!"    \"setCurrentPriority\": {stCur.current.priority},\n" ++
    s!"    \"setCurrentOverridden\": {boolJson stCur.current.overridden},\n" ++
    s!"    \"higherFrameSupersedesOverridden\": {boolJson stHi.current.overridden},\n" ++
    s!"    \"higherFrameEffective\": {stHi.current.effectiveVal},\n" ++
    s!"    \"inheritedDeepDescendantDelivered\": {natListJson inhDelivered}\n" ++
    "  },\n" ++
    "  \"keyedReconcilerAndOwnerElision\": {\n" ++
    s!"    \"duplicateKeyMountedCount\": {dupRec.mounted.length},\n" ++
    s!"    \"duplicateKeyDisposedOwners\": {natListJson dupRec.disposed},\n" ++
    "    \"lisMoveCases\": [\n" ++ String.intercalate ",\n" lisRows ++ "\n    ],\n" ++
    s!"    \"elidesPureStatic\": {boolJson (elidesOwner staticEl)},\n" ++
    s!"    \"elidesWithHandler\": {boolJson (elidesOwner handlerEl)},\n" ++
    s!"    \"elidesWithOnMount\": {boolJson (elidesOwner mountEl)},\n" ++
    s!"    \"elidesWithDynamicProp\": {boolJson (elidesOwner dynEl)},\n" ++
    s!"    \"elidesWithHotReload\": {boolJson (elidesOwner hotEl)}\n" ++
    "  },\n" ++
    "  \"routedEventReentrancy\": {\n" ++
    s!"    \"poolMaxSize\": {ROUTE_POOL_SIZE},\n" ++
    s!"    \"directEventCount\": {dirEvs.length},\n" ++
    s!"    \"handledEventsTooFiredHandlers\": {natListJson hetHandlers},\n" ++
    s!"    \"restoredTunnelMatchesBubble\": {boolJson restoredMatch}\n" ++
    "  },\n" ++
    "  \"compositorDamageAndCulling\": {\n" ++
    s!"    \"maxDirtyRectsCollapseThreshold\": 8,\n" ++
    s!"    \"collapsed9Count\": {collapsed9.length},\n" ++
    s!"    \"collapsed9Rect\": {match collapsed9 with | [r] => rectJson r | _ => "null"},\n" ++
    s!"    \"kept8Count\": {collapsed8.length},\n" ++
    s!"    \"chunkSize\": {CULL_CHUNK_SIZE},\n" ++
    "    \"partialChunkCases\": [\n" ++ String.intercalate ",\n" chunkRows ++ "\n    ],\n" ++
    s!"    \"nanAabbWellOrdered\": {boolJson nanWellOrdered},\n" ++
    "    \"outwardSnapCases\": [\n" ++ String.intercalate ",\n" snapRows ++ "\n    ]\n" ++
    "  },\n" ++
    "  \"layoutIdleRelease\": {\n" ++
    s!"    \"maxPasses\": {LAYOUT_MAX_PASSES},\n" ++
    s!"    \"retainedBufferBytes\": {RETAINED_BUFFER_BYTES},\n" ++
    s!"    \"restingBufferBytes\": {RESTING_BUFFER_BYTES},\n" ++
    s!"    \"preemptedDrainFinalBytes\": {restingAfter.bufBytes},\n" ++
    s!"    \"preemptedDrainPendingJobs\": {restingAfter.pendingJobs}\n" ++
    "  },\n" ++
    "  \"dispatcherAsyncInterleaving\": {\n" ++
    s!"    \"reentrantPollScheduled\": {boolJson execAfter.scheduled},\n" ++
    s!"    \"reentrantPollPolling\": {boolJson execAfter.polling},\n" ++
    s!"    \"reentrantPollRepoll\": {boolJson execAfter.repoll},\n" ++
    s!"    \"atomicSetPriorityStarves\": {boolJson (causesQueueStarvation (atomicSetPriority ⟨PRIO_INACTIVE, PRIO_INACTIVE⟩ PRIO_SEND))},\n" ++
    s!"    \"unsyncedInactiveInSendStarves\": {boolJson (causesQueueStarvation ⟨PRIO_INACTIVE, PRIO_SEND⟩)},\n" ++
    s!"    \"useFutureSlowAfterFastValue\": {ufReadyVal}\n" ++
    "  },\n" ++
    "  \"ropeCrlfAndArenaAnchors\": {\n" ++
    "    \"crlfBoundaryCases\": [\n" ++ String.intercalate ",\n" crlfRows ++ "\n    ],\n" ++
    "    \"anchorOffsetCases\": [\n" ++ String.intercalate ",\n" anchorRows ++ "\n    ]\n" ++
    "  },\n" ++
    "  \"automationStandards\": {\n" ++
    s!"    \"w3cErrorCodeCount\": {autoW3cErrCnt},\n" ++
    s!"    \"executeExtensionCount\": {autoExecCnt},\n" ++
    s!"    \"locatorStrategyCount\": {autoLocCnt},\n" ++
    s!"    \"transportDriverCount\": {autoTransCnt},\n" ++
    s!"    \"osBackendCount\": {autoOsCnt},\n" ++
    s!"    \"standardsRequirementCount\": {autoStdChecks.length},\n" ++
    s!"    \"scriptActionCount\": {autoScriptCnt},\n" ++
    s!"    \"allStandardsComplete\": {boolJson autoAllComplete},\n" ++
    s!"    \"win32MidAbs\": {autoWin32Mid},\n" ++
    s!"    \"cdpAllModifiersMask\": {autoCdpAll},\n" ++
    s!"    \"androidBoundsValidOk\": {boolJson autoAndroidOk.isSome},\n" ++
    s!"    \"androidBoundsInvertedRejected\": {boolJson autoAndroidInv.isNone}\n" ++
    "  },\n" ++
    "  \"verifiedSpecs\": {\n" ++
    s!"    \"stackArrangeNonOverlapping\": {boolJson (FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.checkNonOverlapping vStackRects)},\n" ++
    s!"    \"dockArrangeNonOverlapping\": {boolJson (FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.checkNonOverlapping vDockRects)},\n" ++
    s!"    \"dockArrangeRectCount\": {vDockRects.length},\n" ++
    s!"    \"gridDisjointNonOverlapping\": {boolJson vGridOk},\n" ++
    s!"    \"wrapArrangeNonOverlapping\": {boolJson (FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01.checkNonOverlapping vWrapRects)},\n" ++
    s!"    \"acyclicConvergedPasses\": {vAcyclic.1.passCount},\n" ++
    s!"    \"descentConvergedPasses\": {vDescent.1.passCount},\n" ++
    s!"    \"cyclicBudgetExhausted\": {boolJson (vCyclic.2 == .budgetExhausted)},\n" ++
    s!"    \"cycleWrapForwardFromLast\": {vCycFwd},\n" ++
    s!"    \"cycleWrapBackwardFromZero\": {vCycBwd},\n" ++
    s!"    \"containedStopAtEnd\": {boolJson vContEnd},\n" ++
    s!"    \"imeBlocksNavigation\": {boolJson vImeBlocked},\n" ++
    s!"    \"progpuRemapAltToShiftBit\": {vModAlt},\n" ++
    s!"    \"verifiedStateMachineCount\": {vSmCount},\n" ++
    s!"    \"allStateMachinesWellFormed\": {boolJson vSmWf},\n" ++
    s!"    \"modalOpenFocusTrap\": {boolJson vModalTrap},\n" ++
    s!"    \"wizardCompleteTrace\": \"{vWizardEnd}\"\n" ++
    "  }\n" ++
    "}\n"

/-- What is written from the model of FerroUI.DotNet, by its path in the repository. -/
private def bindingFiles : List (String × String) := [
  ("docs/dotnet-boundary-map.md", FerroLean.Bindings.DotNet.BoundaryPage.page),
  ("docs/performance-map.md", FerroLean.Performance.WorkloadPage.page),
  ("formal/dotnet_budgets.json", FerroLean.Bindings.DotNet.Operations.budgets),
  ("formal/style_vectors.txt", FerroLean.Src.FerroUIBase.StyleCases.vectors 0 200),
  ("formal/style_handler_vectors.txt", FerroLean.Src.FerroUIBase.StyleHandlerCases.vectors 0 300 3)]

/-- Checked Rust & XAML bindings generated directly from kernel-verified `FerroUIVerified` proofs. -/
private def verifiedBindingFiles : List (String × String) := [
  ("src/FerroUI.Verified/verified_bindings.rs",
    FerroLean.Src.FerroUIVerified.BindingCodegenPart02.renderVerifiedBindingsRust),
  ("src/FerroUI.Verified/xaml/VerifiedStateMachines.xaml",
    FerroLean.Src.FerroUIVerified.BindingCodegenPart01.renderAllStateMachinesXaml),
  ("src/FerroUI.Verified/xaml/VerifiedLayoutAndFocus.xaml",
    FerroLean.Src.FerroUIVerified.BindingCodegenPart01.renderLayoutAndFocusXaml)]

def main (args : List String) : IO UInt32 := do
  let payload := formatJson
  match args with
  | ["--write", path] =>
    IO.FS.writeFile path payload
    IO.println s!"[ferroui-conformance] Wrote {path}"
    return 0
  | ["--dotnet", root] =>
    for (path, text) in bindingFiles do
      IO.FS.writeFile (root ++ "/" ++ path) text
      IO.println s!"[ferroui-conformance] Wrote {path}"
    return 0
  | ["--dotnet-file", path] =>
    match bindingFiles.lookup path with
    | some text => IO.print text; return 0
    | none => IO.eprintln s!"No file {path}"; return 1
  | ["--verified-bindings", root] =>
    IO.FS.createDirAll (root ++ "/src/FerroUI.Verified/xaml")
    for (path, text) in verifiedBindingFiles do
      IO.FS.writeFile (root ++ "/" ++ path) text
      IO.println s!"[ferroui-conformance] Wrote {path}"
    return 0
  | ["--verified-file", path] =>
    match verifiedBindingFiles.lookup path with
    | some text => IO.print text; return 0
    | none => IO.eprintln s!"No verified file {path}"; return 1
  | ["--styles", first, count] =>
    IO.print (FerroLean.Src.FerroUIBase.StyleCases.vectors (first.toNat?.getD 0) (count.toNat?.getD 0))
    return 0
  | ["--style-handlers", first, count] =>
    IO.print (FerroLean.Src.FerroUIBase.StyleHandlerCases.vectors (first.toNat?.getD 0) (count.toNat?.getD 0) 3)
    return 0
  | ["--dotnet-places"] =>
    IO.print FerroLean.Bindings.DotNet.BoundaryPage.places
    return 0
  | [] =>
    IO.print payload
    return 0
  | _ =>
    IO.eprintln "Usage: export_conformance [--write <output-path> | --dotnet <root> | --dotnet-file <path> | --verified-bindings <root> | --verified-file <path> | --styles <first> <count> | --style-handlers <first> <count> | --dotnet-places]"
    return 1
