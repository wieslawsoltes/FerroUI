# FerroUI.Avalonia: the Map of the Boundary

Every place where the C ABI and .NET meet: who has the state, its form, how it crosses, and what it costs. This page is written
from the model in `formal/FerroLean/Bindings/Avalonia`, which checks the rules of
[the architecture](avalonia-shim-architecture.md) (section 2.1). Change the model, then write the page with
`lake exe export_conformance --boundary-map ../docs/avalonia-boundary-map.md` in `formal/`.

## Today

| Boundary | State | Who has it | Who writes it | Form | How it crosses | Why | Thread | Kept alive by | Breaks |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Values | Values of properties: numbers, states, structs | FerroUI | FerroUI | 8 slots in the object, an arena for more than 8 bytes | read in place, call, call of .NET | the state is elsewhere | UI | its owner in FerroUI | a reason to cross, proven |
| Object values | Values that are objects of .NET | FerroUI, .NET | FerroUI, .NET | number of a place, the object in the list of its holder; a second property of FerroUI gets it too | read in place, call, call of .NET | the state is elsewhere | UI | .NET; FerroUI has a weak handle | one store, a reason to cross, proven |
| Direct properties | Values of direct properties | .NET, FerroUI | .NET, FerroUI | a field, a dictionary of objects, and the property of FerroUI | call, call of .NET | the state is elsewhere | UI | .NET; FerroUI has a weak handle | one store, a reason to cross |
| Sources | Sources of values and bindings | FerroUI | .NET | a table of numbers, a subject for each | call, call of .NET | code of the application | UI | the process |  |
| Styles | Styles, themes and what they give | .NET, FerroUI | .NET, FerroUI | objects for each element, style and setter; a source for each value | call, call of .NET | the state is elsewhere | UI | .NET; FerroUI has a weak handle | one store, a reason to cross |
| Classes | Style classes and pseudo classes | .NET, FerroUI | .NET, FerroUI | a list of texts on both sides | call, call of .NET | the state is elsewhere | UI | its owner in FerroUI | one store, a reason to cross |
| Markup | Objects that markup makes | .NET | .NET | calls for each object, records of the ring for its values | call | code of the application | UI | a counted handle of .NET |  |
| Tree | Parents and children | .NET, FerroUI | .NET, FerroUI | two lists of .NET for each parent, references in FerroUI | call, call of .NET | the state is elsewhere | UI | a counted handle of .NET | one store, a reason to cross |
| Items | Items of a list and their containers | .NET | .NET | FerroUI has tokens; containers by handle | call, call of .NET | code of the application | UI | .NET; FerroUI has a weak handle |  |
| Selection | Selected items | .NET, FerroUI | .NET, FerroUI | ranges of indexes, compared on both sides | call, call of .NET | the state is elsewhere | UI | the call | one store, a reason to cross |
| Input | Input and routed events | FerroUI | FerroUI, .NET | one event struct for a route | call of .NET, call | code of the application | UI | the call |  |
| Events of FerroUI | Handlers of events of FerroUI | .NET | .NET | a static table of delegates, the number is the token | call of .NET, call | code of the application | UI | a strong reference | no strong handle |
| Layout overrides | Measure and arrange that a class overrides | .NET | .NET | a slot of the virtual table | call of .NET, call | code of the application | UI | .NET; FerroUI has a weak handle |  |
| Layout results | Bounds, sizes and their validity | FerroUI | FerroUI | fields of the object, copied into a struct of 104 bytes | call without transition, call of .NET | the state is elsewhere | UI | its owner in FerroUI | a reason to cross |
| Drawing | What a Render override draws | FerroUI | .NET | a call for each operation, the canvas of the frame for custom drawing | call of .NET, call | code of the application | UI | the call |  |
| Media | Brushes, geometries, pens, effects | FerroUI | .NET | counted handles | call | work of the engine | UI | a counted handle of .NET |  |
| Pixels | Pixels of bitmaps and frames | FerroUI | FerroUI, .NET | rows of bytes, read as a span or copied into a buffer of .NET | read in place, call | work of the engine | UI | a counted handle of .NET | proven |
| Text | Text that is formatted | FerroUI | .NET | characters and runs, pinned while they are read | call | work of the engine | UI | a counted handle of .NET |  |
| Dispatcher | Jobs | .NET | .NET | a place in the queue of FerroUI for each job | call, call of .NET | code of the application | any | the process |  |
| Release | Handles that .NET gives back | .NET | .NET | a queue, 64 handles for a call | call | many changes at once | any | the process |  |
| Object of an element | The .NET object of an element | FerroUI | .NET | a map by address to a weak handle | call | the state is elsewhere | UI | .NET; FerroUI has a weak handle | a reason to cross |
| Start-up | Functions of the ABI, their fingerprint, sizes and offsets | FerroUI | FerroUI | a table of addresses, read once | read in place, call | start-up | UI | the process | proven |
| Signals | Numbers that both sides watch | FerroUI | FerroUI, .NET | columns of 64 bits with bits for what changed | read in place, written in place, set of changes | many changes at once | any | the process | proven |
| Command ring | Writes that wait for one call | .NET | .NET | records of 16 bytes and more | written in place, call | many changes at once | UI | the process | proven |
| Frames | Descriptions of a whole tree | .NET | .NET | records of 8 bytes and more | call | many changes at once | UI | the call |  |
| Culture | Conventions for numbers and dates | .NET | .NET | a struct of texts, sent when it changes | call | start-up | UI | the process |  |
| Popups | Popups, flyouts and menus | FerroUI | FerroUI, .NET | told when they open and close | call, call of .NET | code of the application | UI | .NET; FerroUI has a weak handle |  |

"Breaks" names the rules a boundary does not keep yet. A new breach fails the build until it is repaired.

## The Plan

Records both sides write, sets of changes, blocks of new elements, islands, and one engine for styles. Boundaries that do not change
are left out. "Proven" stands where a law is still to be written before the code.

| Boundary | State | Who has it | Who writes it | Form | How it crosses | Why | Thread | Kept alive by | Breaks |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Values | Values of properties: numbers, states, structs | FerroUI | FerroUI, .NET | the same slots; a word of bits says which values somebody must hear at once | read in place, written in place, call, call of .NET | code of the application | UI | its owner in FerroUI | proven |
| Sets of changes | Records that changed, by the kind of effect | FerroUI | FerroUI, .NET | bitmaps over the numbers of the records, taken before layout, drawing and input | set of changes | many changes at once | UI | the process | proven |
| Object values | Values that are objects of .NET | FerroUI | FerroUI, .NET | a counted pointer to a number; freed numbers come back in a list | read in place, call, set of changes | code of the application | UI | .NET; FerroUI has a weak handle | proven |
| Direct properties | Values of direct properties | .NET | .NET | the field of the class | call | code of the application | UI | .NET; FerroUI has a weak handle |  |
| Sources | Sources of values and bindings | FerroUI | .NET | in the object they give values to | call, call of .NET | code of the application | UI | its owner in FerroUI |  |
| Styles | Styles, themes and what they give | FerroUI | .NET | one tree of rules, frames shared by the elements they match | call, call of .NET | code of the application | UI | a counted handle of .NET |  |
| Classes | Style classes and pseudo classes | FerroUI | FerroUI, .NET | numbers of names, read as a span | read in place, call | work of the engine | UI | its owner in FerroUI | proven |
| Markup | Objects that markup makes | .NET | .NET | a block of birth records with type, parent and values | written in place, call | many changes at once | UI | the call | proven |
| Tree | Parents and children | FerroUI | FerroUI | numbers of records, linked | read in place, call | many changes at once | UI | its owner in FerroUI | proven |
| Selection | Selected items | FerroUI | FerroUI, .NET | ranges of indexes, read as a span | read in place, call, call of .NET | code of the application | UI | its owner in FerroUI | proven |
| Events of FerroUI | Handlers of events of FerroUI | .NET | .NET | in the .NET object of the sender | call of .NET, call | code of the application | UI | .NET; FerroUI has a weak handle |  |
| Layout results | Bounds, sizes and their validity | FerroUI | FerroUI | columns of the record | read in place, set of changes | many changes at once | UI | its owner in FerroUI | proven |
| Object of an element | The .NET object of an element | FerroUI | .NET | number of the island and the place in it, in the element | written in place | no call | UI | .NET; FerroUI has a weak handle | proven |
| Release | Trees that .NET gives back | .NET | .NET | one number for an island | call | many changes at once | any | the process |  |

## Costs

Counted by the model, not timed.

| Operation |  | Calls | Calls of .NET | In place | Bytes copied | Bytes of .NET, short | Bytes of .NET, kept | Finalizers |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Make 1,000 elements | today | 1,000 | 0 | 0 | 0 | 0 | 560,000 | 1,000 |
|  | plan | 1 | 0 | 3,000 | 0 | 0 | 58,000 | 1 |
| Set a value nobody listens to | today | 1 | 1 | 0 | 72 | 96 | 0 | 0 |
|  | plan | 0 | 0 | 3 | 0 | 0 | 0 | 0 |
| Set a value somebody listens to | today | 1 | 1 | 0 | 72 | 96 | 0 | 0 |
|  | plan | 1 | 1 | 0 | 72 | 96 | 0 | 0 |
| Read a value of the object | today | 0 | 0 | 1 | 0 | 0 | 0 | 0 |
|  | plan | 0 | 0 | 1 | 0 | 0 | 0 | 0 |
| Read a value that is inherited or of a style | today | 1 | 0 | 0 | 8 | 0 | 0 | 0 |
|  | plan | 1 | 0 | 0 | 8 | 0 | 0 | 0 |
| Change a class that turns 3 values of a style on | today | 4 | 3 | 0 | 232 | 288 | 312 | 0 |
|  | plan | 1 | 0 | 0 | 4 | 0 | 0 | 0 |
| Attach 1,000 elements, a style with 2 values for each | today | 4,000 | 2,000 | 0 | 144,000 | 192,000 | 504,000 | 0 |
|  | plan | 1 | 0 | 2,000 | 0 | 0 | 0 | 0 |
| Lay out 1,000 elements, 10 with overrides and 5 children each | today | 100 | 20 | 0 | 3,040 | 0 | 0 | 0 |
|  | plan | 100 | 20 | 0 | 3,040 | 0 | 0 | 0 |
| Read the bounds of an element | today | 1 | 0 | 0 | 104 | 0 | 0 | 0 |
|  | plan | 0 | 0 | 1 | 0 | 0 | 0 | 0 |
| Scroll 10 rows with 4 bindings into view | today | 50 | 90 | 0 | 3,600 | 4,800 | 0 | 0 |
|  | plan | 0 | 40 | 150 | 0 | 0 | 0 | 0 |
| Drop 1,000 elements | today | 17 | 0 | 0 | 8,000 | 0 | 0 | 1,000 |
|  | plan | 2 | 0 | 0 | 0 | 0 | 0 | 1 |
| A frame with 100 writes in a window of 100,000 elements | today | 100 | 100 | 0 | 7,200 | 9,600 | 0 | 0 |
|  | plan | 1 | 0 | 1,863 | 0 | 0 | 0 | 0 |

## Times

Measured on an Apple M3 Pro with .NET 11.

| What | Time | Measured with |
| --- | --- | --- |
| a call with a transition of the collector, for a function that does nothing else | 2.1 ns | the library |
| a call without one | 1.4 ns | the library |
| a value read in its slot | 0.9 ns | the library |
| a value compared and written in its slot by .NET | 3.0 ns | the library |
| a value written by a call, 33 ns, and the change told back with its arguments, 31 ns | 64.0 ns | the library |
| a border: FerroUI's object 81 ns, address 33, memory of .NET 35, handle and finalizer 18 | 167.0 ns | the library |
| a border from a birth block, FerroUI's object still made | 104.0 ns | a model |

## Where Time and Memory Are Lost

The wall of tiles: 352,000 elements with 5 values each, and 1 style with 2 values for each (supposed).

| What | Crossings today | in the plan | Kept by .NET today | in the plan | Time lost, about |
| --- | --- | --- | --- | --- | --- |
| Writes nobody listens to | 3,520,000 | 0 | 0 | 0 | 107 ms |
| Values of styles | 1,408,000 | 0 | 171,776,000 | 0 | 45 ms or more |
| Objects of elements | 352,000 | 344 | 197,120,000 | 20,416,000 | 22 ms, and the work of the collector |
