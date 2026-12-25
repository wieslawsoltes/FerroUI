/-!
  # FerroLean.Bindings.DotNet.BoundaryMap

  The places where the C ABI and .NET meet, as data: who has the state, who writes it, the form it has in
  memory, which way it crosses and why, on which thread, and what keeps it alive. `today` is what the code of
  `bindings/dotnet` does; `planned` is the design with birth blocks, columns and islands.
  `BoundaryRules` checks both against the rules of the architecture, `BoundaryPage` writes the page.
-/

namespace FerroLean.Bindings.DotNet.BoundaryMap

inductive Area where
  | values | objectValues | directProperties | sources | bindings | styles | classes | markup | tree | items | selection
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
  /-- The bytes .NET keeps for each element because of this boundary; for styles with one style of two values. -/
  netBytes : Nat := 0
  deriving Repr

def today : List Boundary := [
  { area := .values, state := "Values of properties: numbers, states, structs", owners := [.rust], writers := [.rust, .net],
    form := "8 slots in the object, an arena for more than 8 bytes; 64 bits in the record say which changes somebody hears",
    ways := [.readInPlace, .writeInPlace, .call, .callBack], reason := .applicationCode, alive := .owner },
  { area := .changes, state := "Elements .NET has written to", owners := [.rust], writers := [.rust, .net],
    form := "a list of records, and in each record what its changes have an effect on", ways := [.changeSet], reason := .batch,
    alive := .process },
  { area := .objectValues, state := "Values that are objects of .NET", owners := [.rust, .net], writers := [.rust, .net],
    form := "a counted pointer to the number and the serial of a place; the property of FerroUI beside it gets a number, a text, a handle or a list of numbers",
    ways := [.readInPlace, .call, .callBack], reason := .missingState, alive := .weakHandle },
  { area := .directProperties, state := "Values of direct properties", owners := [.net, .rust], writers := [.net, .rust],
    form := "a field, a dictionary of objects, and the property of FerroUI", ways := [.call, .callBack],
    reason := .missingState, alive := .weakHandle },
  { area := .sources, state := "Sources that .NET gives values from", owners := [.rust], writers := [.net],
    form := "in the store of the object, a table has weak references under numbers", ways := [.call, .callBack], reason := .applicationCode,
    alive := .owner },
  { area := .bindings, state := "Binding expressions", owners := [.net], writers := [.net],
    form := "expressions of .NET, whose values go into the slot of the property; FerroUI has the number of one where it has the setter", ways := [.call, .callBack],
    reason := .applicationCode, alive := .weakHandle },
  { area := .styles, state := "Styles, themes and what they give", owners := [.rust], writers := [.net],
    form := "objects of FerroUI; the setters of a style as structs, given once; their values shared by the elements; the answers for resources in a memory of FerroUI", ways := [.readInPlace, .call, .callBack],
    reason := .applicationCode, alive := .countedHandle },
  { area := .classes, state := "Style classes and pseudo classes", owners := [.net, .rust], writers := [.net, .rust],
    form := "a list of texts in .NET, the numbers of the names in FerroUI", ways := [.call, .callBack], reason := .missingState, alive := .owner },
  { area := .markup, state := "Documents of markup", owners := [.rust], writers := [.rust],
    form := "a tree of nodes in FerroUI, which has .NET make each object", ways := [.call, .callBack],
    reason := .applicationCode, alive := .process },
  { area := .tree, state := "Parents and children", owners := [.rust], writers := [.rust, .net],
    form := "weak references of an element to those above it, and lists of those below it with a version; a list of .NET gives and takes changes as ranges", netBytes := 8,
    ways := [.readInPlace, .leafCall, .call, .callBack], reason := .applicationCode, alive := .owner },
  { area := .items, state := "Items of a list and their containers", owners := [.net], writers := [.net],
    form := "FerroUI has tokens; containers by handle", ways := [.call, .callBack], reason := .applicationCode,
    alive := .weakHandle },
  { area := .selection, state := "Selected items", owners := [.rust], writers := [.rust, .net],
    form := "the model of FerroUI; what changed is told as indexes, and the end of an update where something waits for it", ways := [.call, .callBack],
    reason := .applicationCode, alive := .owner },
  { area := .input, state := "Input and routed events", owners := [.rust], writers := [.rust, .net],
    form := "one event struct for a route", ways := [.callBack, .call], reason := .applicationCode, alive := .call },
  { area := .nativeEvents, state := "Handlers of events of FerroUI", owners := [.net], writers := [.net],
    form := "a handle of the delegate for each subscription, freed with it; connected with the first handler", ways := [.callBack, .call],
    reason := .applicationCode, alive := .strongHandle },
  { area := .layoutOverrides, state := "Measure and arrange that a class overrides", owners := [.net], writers := [.net],
    form := "a slot of the virtual table; what a class overrides is told once", ways := [.callBack, .call], reason := .applicationCode, alive := .weakHandle },
  { area := .layoutResults, state := "Bounds, sizes and their validity", owners := [.rust], writers := [.rust],
    form := "fields of the object, whose places FerroUI tells once", ways := [.readInPlace, .callBack],
    reason := .applicationCode, alive := .owner },
  { area := .drawing, state := "What a Render override draws", owners := [.rust], writers := [.net],
    form := "a record of the ring for each operation, the canvas of the frame for custom drawing", ways := [.callBack, .writeInPlace, .call],
    reason := .applicationCode, alive := .call },
  { area := .media, state := "Brushes, geometries, pens, effects", owners := [.rust], writers := [.net],
    form := "counted handles", ways := [.call], reason := .engineWork, alive := .countedHandle },
  { area := .pixels, state := "Pixels of bitmaps and frames", owners := [.rust], writers := [.rust, .net],
    form := "rows of bytes, read as a span or copied into a buffer of .NET",
    ways := [.readInPlace, .call], reason := .engineWork, alive := .countedHandle },
  { area := .text, state := "Text that is formatted", owners := [.rust], writers := [.net],
    form := "characters and runs, pinned while they are read", ways := [.call], reason := .engineWork,
    alive := .countedHandle },
  { area := .dispatcher, state := "Jobs", owners := [.net], writers := [.net],
    form := "a turn in the queue of FerroUI for each job; the turns of a priority between two jobs of FerroUI are one item with a number, in an atomic word for each priority",
    ways := [.writeInPlace, .call, .callBack], reason := .applicationCode, thread := .any, alive := .process },
  { area := .release, state := "Handles that .NET gives back", owners := [.net], writers := [.net],
    form := "a queue, 64 handles for a call", ways := [.call], reason := .batch, thread := .any, alive := .process },
  { area := .peers, state := "The .NET object of an element", owners := [.rust], writers := [.rust, .net],
    form := "a record of 64 bytes with the number of the handle, which the element knows; made by 64 for a call", netBytes := 144,
    ways := [.readInPlace, .writeInPlace, .call], reason := .batch, alive := .weakHandle },
  { area := .startUp, state := "Functions of the ABI, their fingerprint, sizes and offsets", owners := [.rust],
    writers := [.rust], form := "a table of addresses, read once", ways := [.readInPlace, .call], reason := .startUp,
    alive := .process },
  { area := .signals, state := "Numbers that both sides watch", owners := [.rust], writers := [.rust, .net],
    form := "columns of 64 bits with bits for what changed", ways := [.readInPlace, .writeInPlace, .changeSet],
    reason := .batch, thread := .any, alive := .process },
  { area := .commandRing, state := "What a drawing draws, until its call", owners := [.net], writers := [.net],
    form := "records of 72 bytes and more", ways := [.writeInPlace, .call], reason := .batch, alive := .process },
  { area := .frames, state := "Descriptions of a whole tree", owners := [.net], writers := [.net],
    form := "records of 8 bytes and more", ways := [.call], reason := .batch, alive := .call },
  { area := .culture, state := "Conventions for numbers and dates", owners := [.net], writers := [.net],
    form := "a struct of texts, sent when it changes", ways := [.call], reason := .startUp, alive := .process },
  { area := .popups, state := "Popups, flyouts, menus and dialogs", owners := [.rust], writers := [.rust, .net],
    form := "told when they open and close", ways := [.call, .callBack], reason := .applicationCode,
    alive := .weakHandle } ]

/-- Each boundary is named once, and its state has an owner and a writer. -/
theorem boundaries_are_named_once_with_an_owner :
    (today.map (·.area)).Nodup ∧ today.all (fun b => !b.owners.isEmpty && !b.writers.isEmpty && !b.ways.isEmpty) = true := by
  decide

end FerroLean.Bindings.DotNet.BoundaryMap
