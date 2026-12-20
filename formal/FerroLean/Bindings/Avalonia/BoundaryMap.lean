/-!
  # FerroLean.Bindings.Avalonia.BoundaryMap

  The places where the C ABI and .NET meet, as data: who has the state, who writes it, the form it has in
  memory, which way it crosses and why, on which thread, and what keeps it alive. `today` is what the code of
  `bindings/avalonia` does; `planned` is the design with a table of state, sets of changes and islands.
  `BoundaryRules` checks both against the rules of the architecture, `BoundaryPage` writes the page.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryMap

inductive Area where
  | values | objectValues | directProperties | sources | styles | classes | markup | tree | items | selection
  | input | nativeEvents | layoutOverrides | layoutResults | drawing | media | pixels | text | dispatcher | release
  | peers | startUp | signals | commandRing | frames | culture | popups | changes
  deriving DecidableEq, Repr

inductive Side where
  | rust | net
  deriving DecidableEq, Repr

/-- How the state crosses. -/
inductive Way where
  | readInPlace | writeInPlace | changeSet | call | leafCall | callBack
  deriving DecidableEq, Repr

inductive Thread where
  | ui | any | render
  deriving DecidableEq, Repr

/-- What keeps the state alive. -/
inductive Alive where
  /-- FerroUI, through its tree or its store. -/
  | owner
  /-- A handle that a .NET object counts and gives back. -/
  | countedHandle
  /-- .NET keeps it, and FerroUI knows it by a weak handle. -/
  | weakHandle
  /-- FerroUI or a table without an owner keeps an object of .NET. -/
  | strongHandle
  /-- As long as the process. -/
  | process
  /-- As long as the call. -/
  | call
  deriving DecidableEq, Repr

/-- Why the boundary is crossed by a call at all. -/
inductive Reason where
  /-- Memory says it: no call. -/
  | noCall
  /-- Code of the application runs. -/
  | applicationCode
  /-- The engine works: layout, a tree that changes, text, a picture. -/
  | engineWork
  /-- Many changes go with one call. -/
  | batch
  | startUp
  /-- Only because the state is not where it is needed. -/
  | missingState
  deriving DecidableEq, Repr

structure Boundary where
  area : Area
  state : String
  /-- Who has the state. Two names are two stores. -/
  owners : List Side
  writers : List Side
  form : String
  ways : List Way
  reason : Reason
  thread : Thread := .ui
  alive : Alive
  /-- Whether everything goes through the C ABI and its generated table. -/
  throughAbi : Bool := true
  /-- A law of this suite about the form or the protocol; the name is checked when this file is compiled. -/
  law : Option Lean.Name := none
  source : String
  deriving Repr

def today : List Boundary := [
  { area := .values, state := "Values of properties: numbers, states, structs", owners := [.rust], writers := [.rust],
    form := "8 slots in the object, an arena for more than 8 bytes", ways := [.readInPlace, .call, .callBack],
    reason := .missingState, alive := .owner, source := "native/src/slots.rs" },
  { area := .objectValues, state := "Values that are objects of .NET", owners := [.rust, .net], writers := [.rust, .net],
    form := "number of a place, the object in the list of its holder; a second property of FerroUI gets it too",
    ways := [.readInPlace, .call, .callBack], reason := .missingState, alive := .weakHandle,
    source := "native/src/managed_object.rs" },
  { area := .directProperties, state := "Values of direct properties", owners := [.net, .rust], writers := [.net, .rust],
    form := "a field, a dictionary of objects, and the property of FerroUI", ways := [.call, .callBack],
    reason := .missingState, alive := .weakHandle, source := "src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs" },
  { area := .sources, state := "Sources of values and bindings", owners := [.rust], writers := [.net],
    form := "a table of numbers, a subject for each", ways := [.call, .callBack], reason := .applicationCode,
    alive := .process, source := "native/src/store.rs" },
  { area := .styles, state := "Styles, themes and what they give", owners := [.net, .rust], writers := [.net, .rust],
    form := "objects for each element, style and setter; a source for each value", ways := [.call, .callBack],
    reason := .missingState, alive := .weakHandle, source := "src/Avalonia.Base/Runtime/StylingEngineRuntime.cs" },
  { area := .classes, state := "Style classes and pseudo classes", owners := [.net, .rust], writers := [.net, .rust],
    form := "a list of texts on both sides", ways := [.call, .callBack], reason := .missingState, alive := .owner,
    source := "src/Avalonia.Base/Runtime/CollectionsAndDataRuntime.cs" },
  { area := .markup, state := "Objects that markup makes", owners := [.net], writers := [.net],
    form := "calls for each object, records of the ring for its values", ways := [.call], reason := .applicationCode,
    alive := .countedHandle, source := "src/Avalonia.Markup.Xaml/Runtime/XamlLoaderRuntime.cs" },
  { area := .tree, state := "Parents and children", owners := [.net, .rust], writers := [.net, .rust],
    form := "two lists of .NET for each parent, references in FerroUI", ways := [.call, .callBack],
    reason := .missingState, alive := .countedHandle, source := "src/Avalonia.Base/Runtime/StylingAndVisualRuntime.cs" },
  { area := .items, state := "Items of a list and their containers", owners := [.net], writers := [.net],
    form := "FerroUI has tokens; containers by handle", ways := [.call, .callBack], reason := .applicationCode,
    alive := .weakHandle, source := "native/src/managed.rs" },
  { area := .selection, state := "Selected items", owners := [.net, .rust], writers := [.net, .rust],
    form := "ranges of indexes, compared on both sides", ways := [.call, .callBack], reason := .missingState,
    alive := .call, source := "native/src/managed_selection.rs" },
  { area := .input, state := "Input and routed events", owners := [.rust], writers := [.rust, .net],
    form := "one event struct for a route", ways := [.callBack, .call], reason := .applicationCode, alive := .call,
    source := "native/src/managed_input.rs" },
  { area := .nativeEvents, state := "Handlers of events of FerroUI", owners := [.net], writers := [.net],
    form := "a static table of delegates, the number is the token", ways := [.callBack, .call],
    reason := .applicationCode, alive := .strongHandle,
    source := "src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs" },
  { area := .layoutOverrides, state := "Measure and arrange that a class overrides", owners := [.net], writers := [.net],
    form := "a slot of the virtual table", ways := [.callBack, .call], reason := .applicationCode, alive := .weakHandle,
    source := "native/src/managed.rs" },
  { area := .layoutResults, state := "Bounds, sizes and their validity", owners := [.rust], writers := [.rust],
    form := "fields of the object, copied into a struct of 104 bytes", ways := [.leafCall, .callBack],
    reason := .missingState, alive := .owner, source := "src/FerroUI.Avalonia.Interop/FerroElementBridge.cs" },
  { area := .drawing, state := "What a Render override draws", owners := [.rust], writers := [.net],
    form := "a call for each operation, the canvas of the frame for custom drawing", ways := [.callBack, .call],
    reason := .applicationCode, alive := .call, source := "native/src/custom_draw.rs" },
  { area := .media, state := "Brushes, geometries, pens, effects", owners := [.rust], writers := [.net],
    form := "counted handles", ways := [.call], reason := .engineWork, alive := .countedHandle,
    source := "native/src/managed_media.rs" },
  { area := .pixels, state := "Pixels of bitmaps and frames", owners := [.rust], writers := [.rust, .net],
    form := "rows of bytes, read as a span or copied into a buffer of .NET",
    ways := [.readInPlace, .call], reason := .engineWork, alive := .countedHandle,
    source := "src/Avalonia.Base/Runtime/BitmapRuntime.cs" },
  { area := .text, state := "Text that is formatted", owners := [.rust], writers := [.net],
    form := "characters and runs, pinned while they are read", ways := [.call], reason := .engineWork,
    alive := .countedHandle, source := "native/src/managed_text.rs" },
  { area := .dispatcher, state := "Jobs", owners := [.net], writers := [.net],
    form := "a place in the queue of FerroUI for each job", ways := [.call, .callBack], reason := .applicationCode,
    thread := .any, alive := .process, source := "src/Avalonia.Base/Runtime/ThreadingRuntime.cs" },
  { area := .release, state := "Handles that .NET gives back", owners := [.net], writers := [.net],
    form := "a queue, 64 handles for a call", ways := [.call], reason := .batch, thread := .any, alive := .process,
    source := "src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs" },
  { area := .peers, state := "The .NET object of an element", owners := [.rust], writers := [.net],
    form := "a map by address to a weak handle", ways := [.call], reason := .missingState, alive := .weakHandle,
    source := "native/src/managed.rs" },
  { area := .startUp, state := "Functions of the ABI, their fingerprint, sizes and offsets", owners := [.rust],
    writers := [.rust], form := "a table of addresses, read once", ways := [.readInPlace, .call], reason := .startUp,
    alive := .process, source := "native/src/bound.rs" },
  { area := .signals, state := "Numbers that both sides watch", owners := [.rust], writers := [.rust, .net],
    form := "columns of 64 bits with bits for what changed", ways := [.readInPlace, .writeInPlace, .changeSet],
    reason := .batch, thread := .any, alive := .process, source := "src/FerroUI.Avalonia.Interop/FerroSharedMemory.cs" },
  { area := .commandRing, state := "Writes that wait for one call", owners := [.net], writers := [.net],
    form := "records of 16 bytes and more", ways := [.writeInPlace, .call], reason := .batch, alive := .process,
    source := "native/src/ring.rs" },
  { area := .frames, state := "Descriptions of a whole tree", owners := [.net], writers := [.net],
    form := "records of 8 bytes and more", ways := [.call], reason := .batch, alive := .call,
    source := "src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs" },
  { area := .culture, state := "Conventions for numbers and dates", owners := [.net], writers := [.net],
    form := "a struct of texts, sent when it changes", ways := [.call], reason := .startUp, alive := .process,
    source := "native/src/managed_culture.rs" },
  { area := .popups, state := "Popups, flyouts and menus", owners := [.rust], writers := [.rust, .net],
    form := "told when they open and close", ways := [.call, .callBack], reason := .applicationCode,
    alive := .weakHandle, source := "native/src/managed_popups.rs" } ]

/-- Each boundary is named once, and its state has an owner and a writer. -/
theorem boundaries_are_named_once_with_an_owner :
    (today.map (·.area)).Nodup ∧ today.all (fun b => !b.owners.isEmpty && !b.writers.isEmpty && !b.ways.isEmpty) = true := by
  decide

end FerroLean.Bindings.Avalonia.BoundaryMap
