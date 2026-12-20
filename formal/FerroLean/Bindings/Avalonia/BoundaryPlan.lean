import FerroLean.Bindings.Avalonia.BoundaryMap

/-!
  # FerroLean.Bindings.Avalonia.BoundaryPlan

  The second version of the map: records that both sides write, sets of changed records, birth blocks, islands, and
  one engine for styles. What is not named here stays as `today` has it.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryPlan
open FerroLean.Bindings.Avalonia.BoundaryMap

def changed : List Boundary := [
  { area := .values, state := "Values of properties: numbers, states, structs", owners := [.rust], writers := [.rust, .net],
    form := "the same slots; a word of bits says which values somebody must hear at once",
    ways := [.readInPlace, .writeInPlace, .call, .callBack], reason := .applicationCode, alive := .owner },
  { area := .changes, state := "Records that changed, by the kind of effect", owners := [.rust], writers := [.rust, .net],
    form := "bitmaps over the numbers of the records, taken before layout, drawing and input", ways := [.changeSet],
    reason := .batch, alive := .process },
  { area := .objectValues, state := "Values that are objects of .NET", owners := [.rust], writers := [.rust, .net],
    form := "a counted pointer to a number; freed numbers come back in a list", ways := [.readInPlace, .call, .changeSet],
    reason := .applicationCode, alive := .weakHandle },
  { area := .directProperties, state := "Values of direct properties", owners := [.net], writers := [.net],
    form := "the field of the class", ways := [.call], reason := .applicationCode, alive := .weakHandle },
  { area := .sources, state := "Sources that .NET gives values from", owners := [.rust], writers := [.net],
    form := "in the object they give values to", ways := [.call, .callBack], reason := .applicationCode, alive := .owner },
  { area := .styles, state := "Styles, themes and what they give", owners := [.rust], writers := [.net],
    form := "one tree of rules, frames shared by the elements they match", ways := [.call, .callBack],
    reason := .applicationCode, alive := .countedHandle },
  { area := .classes, state := "Style classes and pseudo classes", owners := [.rust], writers := [.rust, .net],
    form := "numbers of names, read as a span", ways := [.readInPlace, .call], reason := .engineWork, alive := .owner },
  { area := .markup, state := "Documents of markup", owners := [.rust], writers := [.rust],
    form := "a block of birth records for the elements, with type, parent and values", ways := [.writeInPlace, .call],
    reason := .batch, alive := .process },
  { area := .tree, state := "Parents and children", owners := [.rust], writers := [.rust],
    form := "numbers of records, linked", ways := [.readInPlace, .call], reason := .batch, alive := .owner },
  { area := .selection, state := "Selected items", owners := [.rust], writers := [.rust, .net],
    form := "ranges of indexes, read as a span", ways := [.readInPlace, .call, .callBack], reason := .applicationCode,
    alive := .owner },
  { area := .nativeEvents, state := "Handlers of events of FerroUI", owners := [.net], writers := [.net],
    form := "in the .NET object of the sender", ways := [.callBack, .call], reason := .applicationCode,
    alive := .weakHandle },
  { area := .layoutResults, state := "Bounds, sizes and their validity", owners := [.rust], writers := [.rust],
    form := "columns of the record", ways := [.readInPlace, .changeSet], reason := .batch, alive := .owner },
  { area := .peers, state := "The .NET object of an element", owners := [.rust], writers := [.net],
    form := "number of the island and the place in it, in the element", netBytes := 58, ways := [.writeInPlace], reason := .noCall,
    alive := .weakHandle },
  { area := .release, state := "Trees that .NET gives back", owners := [.net], writers := [.net],
    form := "one number for an island", ways := [.call], reason := .batch, thread := .any, alive := .process } ]

def planned : List Boundary := changed ++ today.filter (fun b => changed.all (fun c => c.area != b.area))

/-- The plan has an entry for each area of today, and one for the sets of changes. -/
theorem plan_leaves_no_boundary_out :
    (today.map (·.area)).all (fun a => (planned.map (·.area)).contains a) = true ∧
    (planned.map (·.area)).Nodup ∧ (today.map (·.area)).Nodup := by decide

end FerroLean.Bindings.Avalonia.BoundaryPlan
