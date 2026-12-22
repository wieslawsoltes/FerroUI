# FerroUI.DotNet: the Map of the Boundary

Every place where the C ABI and .NET meet: who has the state, its form, how it crosses, what it costs, how long it lives, and where the code and the proofs are.

**How this page is kept current.** It is written from the model in [`formal/FerroLean/Bindings/Avalonia`](../formal/FerroLean/Bindings/Avalonia), and the gate compares the two. A change of a boundary changes the model, the code and this page in one commit:

1. Change the model: the boundary in `BoundaryMap.lean`, its code in `BoundaryPlaces.lean`, its cost in `OperationCosts.lean`, its lifetime in `Lifetimes.lean`.
2. In `formal/`, write what is made from it: `lake exe export_conformance --avalonia ..`
3. Run `python3 formal/tools/verify.py`. It fails when a rule of [the architecture](dotnet-architecture.md#21-mandatory-rules-for-every-change) is broken without being named, when a file, function or test that is linked here is gone, when a line the model relies on has changed, and when this page is not the one the model writes.

Contents: [the whole](#the-whole), [who owns what](#who-owns-what), [a frame](#a-frame), [four stories](#four-stories), [index](#index), [boundaries](#boundaries), [lifetimes](#lifetimes), [costs](#costs), [what to do next](#what-to-do-next).

In the diagrams **purple** is .NET, **orange** is FerroUI, **green** is memory both use, and **grey** is what neither owns. Dotted arrows are said to be of today or of the plan, or name without keeping alive.

## The Whole

```mermaid
flowchart TB
  app["Application and libraries"]:::outside
  api["Public API<br/>that of the official packages"]:::net
  calls["Generated calls"]:::net
  objects["Objects of the application<br/>handlers, data, bindings, overrides"]:::net
  slots["Values, records, pixels, signals<br/>used where they are"]:::shared
  abi["C ABI"]:::rust
  store["Property store, markup"]:::rust
  engine["Tree, styles, layout, input, text"]:::rust
  recording["Recording of a frame"]:::rust
  render["Renderer, its own thread"]:::rust
  gpu["GPU"]:::outside
  app -->|"members, unchanged"| api
  api -->|"read and written in place"| slots
  api -->|"everything else"| calls
  calls -->|"call"| abi
  abi --> store
  abi --> engine
  store -->|"written in place"| slots
  engine -->|"call of .NET, where a class overrides or listens"| objects
  store -->|"call of .NET, for a change somebody hears"| objects
  engine -->|"draws"| recording
  recording -->|"handed over"| render
  render -->|"commands"| gpu
  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff
  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff
  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff
  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff
```

## Who Owns What

Today:

```mermaid
flowchart LR
  net["Only .NET has it<br/><br/>Bindings<br/>Items<br/>Events of FerroUI<br/>Layout Overrides<br/>Dispatcher<br/>Release<br/>Ring of Drawings<br/>Frames<br/>Culture"]:::net
  shared["Both use one memory<br/><br/>Values<br/>Sets of Changes<br/>Styles<br/>Tree<br/>Layout Results<br/>Drawing<br/>Pixels<br/>Object of an Element<br/>Start-Up<br/>Signals"]:::shared
  rust["Only FerroUI has it<br/><br/>Sources<br/>Markup<br/>Selection<br/>Input<br/>Media<br/>Text<br/>Popups"]:::rust
  both["Each has its own copy<br/><br/>Object Values<br/>Direct Properties<br/>Classes"]:::outside
  net -->|"reads, writes"| shared
  rust -->|"reads, writes"| shared
  net -.->|"keeps in step"| both
  rust -.->|"keeps in step"| both
  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff
  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff
  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff
  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff
```

Planned:

```mermaid
flowchart LR
  net["Only .NET has it<br/><br/>Direct Properties<br/>Events of FerroUI<br/>Release<br/>Bindings<br/>Items<br/>Layout Overrides<br/>Dispatcher<br/>Ring of Drawings<br/>Frames<br/>Culture"]:::net
  shared["Both use one memory<br/><br/>Object Values<br/>Classes<br/>Markup<br/>Tree<br/>Selection<br/>Layout Results<br/>Object of an Element<br/>Values<br/>Sets of Changes<br/>Drawing<br/>Pixels<br/>Start-Up<br/>Signals"]:::shared
  rust["Only FerroUI has it<br/><br/>Styles<br/>Sources<br/>Input<br/>Media<br/>Text<br/>Popups"]:::rust
  net -->|"reads, writes"| shared
  rust -->|"reads, writes"| shared
  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff
  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff
  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff
  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff
```

## A Frame

From a write to the pixels.

```mermaid
flowchart TB
  write["A property is set"]:::net
  slot["Its slot"]:::shared
  list["List of changed records"]:::shared
  notify["Notification"]:::rust
  handlers["Handlers, overrides"]:::net
  take["Before a pass:<br/>the list is taken once"]:::rust
  styles["Styles"]:::rust
  layout["Measure and arrange<br/>what is marked"]:::rust
  overrides["Overrides of the application"]:::net
  record["Recording of what changed"]:::rust
  render["Renderer, its own thread"]:::rust
  pixels["Pixels"]:::outside
  write -->|"FerroUI does not hear it: in place"| slot
  write -->|"what it has an effect on"| list
  write -->|"FerroUI hears it: call"| notify
  write -->|".NET hears it: told there"| handlers
  notify -->|"call of .NET"| handlers
  notify -->|"marks the element"| take
  list --> take
  take --> styles
  styles --> layout
  layout -->|"call of .NET"| overrides
  overrides -->|"what they write, taken when they return"| list
  layout --> record
  record -->|"handed over"| render
  render -->|"GPU"| pixels
  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff
  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff
  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff
  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff
```

## Four Stories

Each arrow between .NET and FerroUI is a crossing; the model checks that there are as many as the costs say.

### A Value Nobody Listens To

Today:

```mermaid
sequenceDiagram
  participant App as Application
  participant Net as .NET
  participant Memory as Shared memory
  participant Ferro as FerroUI
  App->>Net: sets a property
  Net->>Memory: no watch bit, so the value goes into its slot
  Net->>Memory: notes the effect, and the record in the list
  Ferro->>Memory: takes the list before it lays out
```

### A Value a Handler of .NET Hears

Today:

```mermaid
sequenceDiagram
  participant App as Application
  participant Net as .NET
  participant Memory as Shared memory
  participant Ferro as FerroUI
  App->>Net: sets a property
  Net->>Memory: FerroUI does not hear it, so the value goes into its slot
  Net->>Memory: notes the effect, and the record in the list
  Net->>App: calls the handlers
  Ferro->>Memory: takes the list before it lays out
```

### The Source of a Binding Changes

Today:

```mermaid
sequenceDiagram
  participant App as Application
  participant Net as .NET
  participant Memory as Shared memory
  participant Ferro as FerroUI
  App->>Net: a member changed
  Net->>Net: runs the steps of the path
  Net->>Memory: writes the property itself
```

### A Class Turns Three Values of a Style On

Today:

```mermaid
sequenceDiagram
  participant App as Application
  participant Net as .NET
  participant Memory as Shared memory
  participant Ferro as FerroUI
  App->>Net: adds a class
  Net->>Ferro: the class as a text
  Ferro->>Ferro: turns the styles that ask for it
  Ferro->>Memory: their values count, for every element that shares them
```

Planned:

```mermaid
sequenceDiagram
  participant App as Application
  participant Net as .NET
  participant Memory as Shared memory
  participant Ferro as FerroUI
  App->>Net: adds a class
  Net->>Ferro: the number of the class
  Ferro->>Ferro: matches the styles, shares the frame
  Ferro->>Memory: the values of the frame count
```

## Index

"Breaks" names the rules a boundary does not keep yet. A new breach fails the build.

| Boundary | State | Who has it | How it crosses | Why | Breaks |
| --- | --- | --- | --- | --- | --- |
| [Values](#values) | Values of properties: numbers, states, structs | FerroUI | read in place, written in place, call, call of .NET | code of the application |  |
| [Sets of Changes](#sets-of-changes) | Elements .NET has written to | FerroUI | set of changes | many changes at once |  |
| [Object Values](#object-values) | Values that are objects of .NET | FerroUI, .NET | read in place, call, call of .NET | the state is elsewhere | one store, a reason to cross |
| [Direct Properties](#direct-properties) | Values of direct properties | .NET, FerroUI | call, call of .NET | the state is elsewhere | one store, a reason to cross |
| [Sources](#sources) | Sources that .NET gives values from | FerroUI | call, call of .NET | code of the application |  |
| [Bindings](#bindings) | Binding expressions | .NET | call, call of .NET | code of the application |  |
| [Styles](#styles) | Styles, themes and what they give | FerroUI | read in place, call, call of .NET | code of the application |  |
| [Classes](#classes) | Style classes and pseudo classes | .NET, FerroUI | call, call of .NET | the state is elsewhere | one store, a reason to cross |
| [Markup](#markup) | Documents of markup | FerroUI | call, call of .NET | code of the application |  |
| [Tree](#tree) | Parents and children | FerroUI | read in place, call without transition, call, call of .NET | code of the application |  |
| [Items](#items) | Items of a list and their containers | .NET | call, call of .NET | code of the application |  |
| [Selection](#selection) | Selected items | FerroUI | call, call of .NET | code of the application |  |
| [Input](#input) | Input and routed events | FerroUI | call of .NET, call | code of the application |  |
| [Events of FerroUI](#events-of-ferroui) | Handlers of events of FerroUI | .NET | call of .NET, call | code of the application | no strong handle |
| [Layout Overrides](#layout-overrides) | Measure and arrange that a class overrides | .NET | call of .NET, call | code of the application |  |
| [Layout Results](#layout-results) | Bounds, sizes and their validity | FerroUI | read in place, call of .NET | code of the application | proven |
| [Drawing](#drawing) | What a Render override draws | FerroUI | call of .NET, written in place, call | code of the application |  |
| [Media](#media) | Brushes, geometries, pens, effects | FerroUI | call | work of the engine |  |
| [Pixels](#pixels) | Pixels of bitmaps and frames | FerroUI | read in place, call | work of the engine | proven |
| [Text](#text) | Text that is formatted | FerroUI | call | work of the engine |  |
| [Dispatcher](#dispatcher) | Jobs | .NET | written in place, call, call of .NET | code of the application |  |
| [Release](#release) | Handles that .NET gives back | .NET | call | many changes at once |  |
| [Object of an Element](#object-of-an-element) | The .NET object of an element | FerroUI | read in place, written in place, call | many changes at once | light |
| [Start-Up](#start-up) | Functions of the ABI, their fingerprint, sizes and offsets | FerroUI | read in place, call | start-up | proven |
| [Signals](#signals) | Numbers that both sides watch | FerroUI | read in place, written in place, set of changes | many changes at once | proven |
| [Ring of Drawings](#ring-of-drawings) | What a drawing draws, until its call | .NET | written in place, call | many changes at once |  |
| [Frames](#frames) | Descriptions of a whole tree | .NET | call | many changes at once |  |
| [Culture](#culture) | Conventions for numbers and dates | .NET | call | start-up |  |
| [Popups](#popups) | Popups, flyouts, menus and dialogs | FerroUI | call, call of .NET | code of the application |  |

## Boundaries

### Values

An object of FerroUI has eight slots for values of its own. .NET finds the number of a property among them and reads the value where it is; a value is written there too unless FerroUI hears of its change, and .NET tells the change to its own handlers. All others are written by a call, and the change is told back. What is inherited is read once for all that inherit from the same object.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** 8 slots in the object, an arena for more than 8 bytes; 64 bits in the record say which changes somebody hears.
- **Cost:**
  - Set a value nobody listens to: 0 crossings, 0 bytes of .NET; planned 0 crossings, 0 bytes of .NET
  - Read a value of the object: 0 crossings, 0 bytes of .NET; planned 0 crossings, 0 bytes of .NET
  - Read a value that is inherited: 0 crossings, 0 bytes of .NET; planned 0 crossings, 0 bytes of .NET
  - A frame with 100 writes nobody hears in a window of 100,000 elements: 2 crossings, 0 bytes of .NET; planned 2 crossings, 0 bytes of .NET
- **Laws:** [`every_read_agrees`](../formal/FerroLean/Bindings/Avalonia/SlotReading.lean), [`exact_flag_is_right_and_calls_less`](../formal/FerroLean/Bindings/Avalonia/SlotReading.lean), [`slots_may_be_compared_first`](../formal/FerroLean/Bindings/Avalonia/SlotReading.lean), [`current_value_has_no_slot`](../formal/FerroLean/Bindings/Avalonia/SlotReading.lean), [`clearing_an_unseen_property_changes_nothing`](../formal/FerroLean/Bindings/Avalonia/SlotReading.lean), [`put_is_the_write_of_the_store`](../formal/FerroLean/Bindings/Avalonia/DirectWrite.lean), [`what_is_put_is_read`](../formal/FerroLean/Bindings/Avalonia/DirectWrite.lean), [`frames_above_have_to_be_asked`](../formal/FerroLean/Bindings/Avalonia/DirectWrite.lean), [`what_was_seen_is_read`](../formal/FerroLean/Bindings/Avalonia/SeenValues.lean), [`a_default_is_not_for_others`](../formal/FerroLean/Bindings/Avalonia/SeenValues.lean), [`settled_sides_show_the_same`](../formal/FerroLean/Bindings/Avalonia/Givers.lean), [`a_write_on_both_sides_settles`](../formal/FerroLean/Bindings/Avalonia/Givers.lean), [`an_equal_value_is_no_giver`](../formal/FerroLean/Bindings/Avalonia/Givers.lean), [`one_listener_marks_one`](../formal/FerroLean/Src/FerroUIBase/LanguageBinding.lean), [`an_answer_has_the_effect_of_every_handler`](../formal/FerroLean/Src/FerroUIBase/LanguageBinding.lean), [`a_listener_has_its_bit`](../formal/FerroLean/Src/FerroUIBase/LanguageBinding.lean), [`every_store_is_sound`](../formal/FerroLean/Src/FerroUIBase/CompactSlotWrites.lean), [`waiting_is_no_difference`](../formal/FerroLean/Bindings/Avalonia/AnswerRecords.lean), [`an_answer_is_a_callback`](../formal/FerroLean/Bindings/Avalonia/AnswerRecords.lean), [`a_value_after_the_event_is_seen`](../formal/FerroLean/Bindings/Avalonia/AnswerRecords.lean), [`told_in_the_order_they_happened`](../formal/FerroLean/Bindings/Avalonia/FirstElements.lean), [`the_child_is_held_at_each_moment`](../formal/FerroLean/Bindings/Avalonia/FirstElements.lean), [`what_waits_names_no_object_that_may_be_gone`](../formal/FerroLean/Bindings/Avalonia/FirstElements.lean), [`each_change_is_heard_once_and_in_order`](../formal/FerroLean/Bindings/Avalonia/SecondHalves.lean), [`waiting_is_heard_by_nobody`](../formal/FerroLean/Bindings/Avalonia/SecondHalves.lean), [`both_have_the_corrected_value`](../formal/FerroLean/Bindings/Avalonia/SecondHalves.lean), [`without_the_order_the_older_value_is_heard_last`](../formal/FerroLean/Bindings/Avalonia/SecondHalves.lean), [`an_unmarked_change_undoes_the_correction`](../formal/FerroLean/Bindings/Avalonia/SecondHalves.lean), [`what_was_put_is_read`](../formal/FerroLean/Bindings/Avalonia/CellsInPlace.lean), [`others_stay`](../formal/FerroLean/Bindings/Avalonia/CellsInPlace.lean), [`a_remembered_box_is_old`](../formal/FerroLean/Bindings/Avalonia/CellsInPlace.lean), [`a_member_of_two_cells_has_no_place`](../formal/FerroLean/Bindings/Avalonia/CellsInPlace.lean), [`read_costs_no_call`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`unheard_change_never_crosses`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`a_write_makes_no_callback`](../formal/FerroLean/Bindings/Avalonia/AnswerRecords.lean).
- **Code:** [`StoreLayout`](../src/FerroUI.Base/property_store/value_store.rs), [`ferro_avalonia_slot_write`](../bindings/avalonia/native/src/slots.rs), [`ferro_avalonia_slot_over`](../bindings/avalonia/native/src/slots.rs), [`tell`](../bindings/avalonia/native/src/store.rs), [`deliver`](../bindings/avalonia/native/src/store.rs), [`deliver_all`](../bindings/avalonia/native/src/store.rs), [`second_half`](../bindings/avalonia/native/src/store.rs), [`settled`](../bindings/avalonia/native/src/store.rs), [`SlotOf`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroSlots.cs), [`Inherited`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroSlots.cs), [`Add`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroSlots.cs), [`effects_on`](../src/FerroUI.Base/language_binding.rs), [`CellPlace`](../src/FerroUI.Base/language_binding.rs), [`ferro_avalonia_cells`](../bindings/avalonia/native/src/cells.rs), [`ValueChanged`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs).
- **Tests:** [`TestPropertySystem`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestQuietWrites`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestAuthenticDefaultsAndInheritance`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestInheritedValues`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestWhoGivesAValue`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestRefusedValues`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.values.told_back`, `avalonia.values.write_is_a_call`, `avalonia.values.read_in_place`, `avalonia.values.filter_then_compare`, `avalonia.values.number_below_unused`, `avalonia.values.last_slot_fills_the_gap`, `avalonia.values.promotion_calls_nobody`, `avalonia.values.new_slot_is_asked_for`, `avalonia.values.borrowed_value_is_not_written`, `avalonia.values.seen_by_the_same_holder`, `avalonia.values.default_is_of_the_class`, `avalonia.values.inherited_is_not_given`, `avalonia.values.same_value_from_another_giver`, `avalonia.values.waits_after_the_last_listener`, `avalonia.values.told_before_the_next`, `avalonia.values.both_before_the_event`, `avalonia.values.marked_as_given`, `avalonia.values.told_before_a_correction`, `avalonia.values.nobody_else_follows`, `avalonia.values.first_element_waits`, `avalonia.values.outer_writes_tell_first`, `avalonia.values.member_only_reads_its_cell`, `avalonia.values.box_is_read_each_time` in [contracts.json](../formal/contracts.json).
- **Open:** In a program compiled ahead of time the override of OnPropertyChanged is not found, and a class that has a second member of the name throws. Find may ask the flag for rare values in place of the pointer to the block, compare before it looks at the filter, and answer IsSet, IsAnimating, the priority and the base value for what is in a slot; clearing a property without its bit needs no call.

### Sets of Changes

What .NET wrote without a call has an effect on the layout or the drawing. It is noted in the record, and the record in a list, which FerroUI takes before it looks.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** the process.
- **Form:** a list of records, and in each record what its changes have an effect on.
- **Cost:**
  - A frame with 100 writes nobody hears in a window of 100,000 elements: 2 crossings, 0 bytes of .NET; planned 2 crossings, 0 bytes of .NET
- **Laws:** [`empty_lists_owe_nothing`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`the_next_take_gives_everything`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`nobody_gets_what_is_anothers`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`making_room_first_keeps_it`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`marking_before_there_is_room_loses_the_object`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`a_record_that_leaves_nothing_loses_the_change`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`a_last_look_misses_nothing`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`a_pass_that_asks_both_ends_with_nothing`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`a_pass_without_a_last_look_ends_too_early`](../formal/FerroLean/Bindings/Avalonia/ChangeTakes.lean), [`frame_crossings`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`FerroChanges`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroChanges.cs), [`take`](../bindings/avalonia/native/src/changes.rs), [`take_noted`](../bindings/avalonia/native/src/changes.rs), [`leave`](../bindings/avalonia/native/src/changes.rs), [`look`](../src/FerroUI.Base/language_binding.rs).
- **Tests:** [`TestQuietWrites`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs).
- **Source contracts:** `avalonia.sets_of_changes.room_then_marked`, `avalonia.sets_of_changes.one_after_the_other`, `avalonia.sets_of_changes.taken_before_a_pass`, `avalonia.sets_of_changes.taken_after_a_round`, `avalonia.sets_of_changes.taken_before_a_release`, `avalonia.sets_of_changes.left_to_the_object`, `avalonia.sets_of_changes.a_record_leaves_its_effects`, `avalonia.sets_of_changes.until_both_are_empty`, `avalonia.sets_of_changes.taken_by_the_call`, `avalonia.sets_of_changes.one_of_them_takes` in [contracts.json](../formal/contracts.json).

### Object Values

A value that only .NET has, as a data context, stays in .NET at a place of the object that gave it. FerroUI counts its copies of the place, and says when none is left. Where FerroUI has a property for it with a type .NET does not share, that gets the value in one of four forms: a number, a text, a handle or a list of numbers. The transitions of an element are a list there that follows the one of .NET in one pass, and keeps the object of each that stays.

- **Who has it:** FerroUI, .NET. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** a counted pointer to the number and the serial of a place; the property of FerroUI beside it gets a number, a text, a handle or a list of numbers.
- **Planned:** a counted pointer to a number; freed numbers come back in a list; read in place, call, set of changes; FerroUI has it.
- **Laws:** [`a_copy_finds_its_object`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`a_form_never_finds_another_object`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`a_freed_place_is_not_given_out`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`nothing_is_kept_without_a_copy`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`a_form_is_freed_once`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`every_question_is_defined`](../formal/FerroLean/Bindings/Avalonia/ObjectPlaceResults.lean), [`both_have_one_value`](../formal/FerroLean/Bindings/Avalonia/ValuesGivenBack.lean), [`a_value_of_net_does_not_come_back`](../formal/FerroLean/Bindings/Avalonia/ValuesGivenBack.lean), [`a_mark_that_stays_hides_a_handler`](../formal/FerroLean/Bindings/Avalonia/ValuesGivenBack.lean), [`a_text_is_read_only_by_its_object`](../formal/FerroLean/Bindings/Avalonia/WaitingTexts.lean), [`the_next_take_gives_the_text`](../formal/FerroLean/Bindings/Avalonia/WaitingTexts.lean), [`without_the_time_it_is_the_text_of_another`](../formal/FerroLean/Bindings/Avalonia/WaitingTexts.lean), [`the_list_is_the_one_given`](../formal/FerroLean/Bindings/Avalonia/ListsFollowed.lean), [`one_that_stays_is_the_same`](../formal/FerroLean/Bindings/Avalonia/ListsFollowed.lean), [`filled_again_loses_what_runs`](../formal/FerroLean/Bindings/Avalonia/ListsFollowed.lean).
- **Code:** [`ManagedObject`](../bindings/avalonia/native/src/managed_object.rs), [`Freed`](../bindings/avalonia/native/src/managed_object.rs), [`FerroHeld`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroHeld.cs), [`FerroFreed`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroHeld.cs), [`FerroWeak`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroWeak.cs), [`NeedsSync`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaPropertyRuntime.cs), [`Give`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs), [`ferro_avalonia_set_number`](../bindings/avalonia/native/src/values.rs), [`ferro_avalonia_set_text`](../bindings/avalonia/native/src/values.rs), [`ferro_avalonia_set_handle`](../bindings/avalonia/native/src/values.rs), [`give_back`](../bindings/avalonia/native/src/store.rs), [`ferro_avalonia_transitions_set`](../bindings/avalonia/native/src/managed_animations.rs).
- **Tests:** [`TestPropertySystem`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.object_values.last_copy_frees`, `avalonia.object_values.serial_is_compared`, `avalonia.object_values.list_then_handle`, `avalonia.object_values.handles_are_never_given_back`, `avalonia.object_values.second_property`, `avalonia.object_values.a_handle_of_a_value`, `avalonia.object_values.given_back_unless_it_came_from_there`, `avalonia.object_values.marked_while_the_second_is_written`, `avalonia.object_values.text_has_its_time`, `avalonia.object_values.list_follows_in_one_pass` in [contracts.json](../formal/contracts.json).
- **Open:** one store, a reason to cross.

### Direct Properties

A direct property has its value in a field of its class. A dictionary in .NET and a property of FerroUI have it a second and a third time.

- **Who has it:** .NET, FerroUI. **Who writes it:** .NET, FerroUI. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** a field, a dictionary of objects, and the property of FerroUI.
- **Planned:** the field of the class; call; .NET has it.
- **Laws:** none yet.
- **Code:** [`SetAndRaise`](../bindings/avalonia/src/Avalonia.Base/Generated/Originals/AvaloniaObject.g.cs), [`Direct`](../bindings/avalonia/tools/FerroUI.Avalonia.Generator/ElementBinder.cs).
- **Tests:** [`TestPropertySystem`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestControlsAndLayout`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.direct_properties.second_store` in [contracts.json](../formal/contracts.json).
- **Open:** one store, a reason to cross.

### Sources

An observable or a style of .NET gives a property one value after another at a priority. The store of the object has an entry for them, which takes each value itself, tells nobody of one while another value hides it, and goes with the object.

- **Who has it:** FerroUI. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** in the store of the object, a table has weak references under numbers.
- **Laws:** [`same_answers`](../formal/FerroLean/Src/FerroUIBase/GivenValues.lean), [`same_told`](../formal/FerroLean/Src/FerroUIBase/GivenValues.lean), [`nobody_hears_what_rests`](../formal/FerroLean/Src/FerroUIBase/GivenValues.lean), [`an_old_number_finds_no_other_source`](../formal/FerroLean/Bindings/Avalonia/SourceTable.lean), [`full_table_is_swept_for_each_add`](../formal/FerroLean/Bindings/Avalonia/SourceTable.lean), [`table_that_grows_is_swept_rarely`](../formal/FerroLean/Bindings/Avalonia/SourceTable.lean).
- **Code:** [`ferro_avalonia_store_open`](../bindings/avalonia/native/src/store.rs), [`GivenValues`](../src/FerroUI.Base/language_binding.rs), [`ValueSource`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs).
- **Tests:** [`TestDataBinding`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestPropertySystem`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.sources.given_at_a_priority`, `avalonia.sources.an_entry_takes_its_values`, `avalonia.sources.nobody_is_told_while_it_rests`, `avalonia.sources.number_has_uses`, `avalonia.sources.swept_when_full`, `avalonia.sources.grows_when_little_is_found`, `avalonia.sources.refused_value_is_emptied` in [contracts.json](../formal/contracts.json).

### Bindings

A binding is an expression of .NET, that of the official package: its mode, fallback, converter and errors concern objects of .NET alone. FerroUI reads its path once for each text, and finds the ancestor or the templated parent it starts at. Its values go into the slot of the property, or into a source of the store. FerroUI follows a resource and a property of the templated parent by itself, and asks for an expression where it has the setter, as in a style. A converter of FerroUI is one call; an answer that is one of the values it got comes back as its place, so that .NET has the same object.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** expressions of .NET, whose values go into the slot of the property; FerroUI has the number of one where it has the setter.
- **Cost:**
  - The source of a binding changes: 0 crossings, 80 bytes of .NET; planned 0 crossings, 0 bytes of .NET
- **Laws:** [`an_old_number_finds_no_other_source`](../formal/FerroLean/Bindings/Avalonia/SourceTable.lean), [`told_once_for_each_change`](../formal/FerroLean/Bindings/Avalonia/Followed.lean), [`nobody_is_told_after_its_end`](../formal/FerroLean/Bindings/Avalonia/Followed.lean), [`event_tells_one_that_ended`](../formal/FerroLean/Bindings/Avalonia/Followed.lean), [`first_followed_is_told_first`](../formal/FerroLean/Bindings/Avalonia/Followed.lean), [`texts_come_as_they_were_given`](../formal/FerroLean/Bindings/Avalonia/PathTexts.lean), [`nodes_are_read_back`](../formal/FerroLean/Bindings/Avalonia/PathTexts.lean), [`a_value_that_comes_back_is_the_same_object`](../formal/FerroLean/Bindings/Avalonia/ValuesByPlace.lean), [`the_parameter_comes_back_as_well`](../formal/FerroLean/Bindings/Avalonia/ValuesByPlace.lean), [`a_new_value_is_none_of_them`](../formal/FerroLean/Bindings/Avalonia/ValuesByPlace.lean), [`equal_values_would_be_one_object`](../formal/FerroLean/Bindings/Avalonia/ValuesByPlace.lean).
- **Code:** [`BindingCalls`](../bindings/avalonia/native/src/managed_binding.rs), [`BoundValues`](../bindings/avalonia/native/src/managed_binding.rs), [`ferro_avalonia_follow`](../bindings/avalonia/native/src/managed_binding.rs), [`ferro_avalonia_path`](../bindings/avalonia/native/src/managed_paths.rs), [`ferro_avalonia_element_follow`](../bindings/avalonia/native/src/managed_elements.rs), [`ferro_avalonia_convert`](../bindings/avalonia/native/src/managed_convert.rs), [`NativeBindings`](../bindings/avalonia/src/Avalonia.Base/Runtime/BindingRuntime.cs), [`ValueSource`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs).
- **Tests:** [`TestDataBinding`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestInlinesAndMultiBindingInpc`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.bindings.asked_for_with_a_number`, `avalonia.bindings.over_is_asked`, `avalonia.bindings.shown_is_followed_first`, `avalonia.bindings.separator_is_refused`, `avalonia.bindings.a_value_that_was_given_is_told_by_its_place`, `avalonia.bindings.the_parameter_comes_after_the_values` in [contracts.json](../formal/contracts.json).
- **Open:** A number goes through the expression in a box, which the collector takes.

### Styles

The styles and themes that .NET loads are objects of FerroUI, which matches them and shares their values between the elements. A style gives its setters once, when it first matches an element, and again after they changed. FerroUI asks .NET for what only it knows: an object a template builds, a resource, whether two objects are equal, and to run an animation. A resource .NET asks for is answered once; .NET reads the answer in the memory of FerroUI as long as nothing changed.

- **Who has it:** FerroUI. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** a counted handle of .NET.
- **Form:** objects of FerroUI; the setters of a style as structs, given once; their values shared by the elements; the answers for resources in a memory of FerroUI.
- **Planned:** one tree of rules, frames shared by the elements they match; call, call of .NET; FerroUI has it.
- **Cost:**
  - Attach 1,000 elements, a style with 2 plain values for each: 1,000 crossings, 8,000 bytes of .NET; planned 1 crossings, 0 bytes of .NET
  - Change a class that turns 3 values of a style on: 1 crossings, 0 bytes of .NET; planned 1 crossings, 0 bytes of .NET
- **Laws:** [`winner_is_the_strongest`](../formal/FerroLean/Src/FerroUIBase/StyleFrames.lean), [`last_of_equals_wins`](../formal/FerroLean/Src/FerroUIBase/StyleFrames.lean), [`turning_changes_only_its_properties`](../formal/FerroLean/Src/FerroUIBase/StyleFrames.lean), [`frame_may_be_split`](../formal/FerroLean/Src/FerroUIBase/StyleFrames.lean), [`shared_bit_reaches_other_elements`](../formal/FerroLean/Src/FerroUIBase/StyleSharing.lean), [`one_rank_for_all_elements_is_wrong`](../formal/FerroLean/Src/FerroUIBase/StyleSharing.lean), [`current_value_outlives_its_frame`](../formal/FerroLean/Src/FerroUIBase/StyleSharing.lean), [`a_set_is_what_the_element_gets`](../formal/FerroLean/Src/FerroUIBase/StyleSets.lean), [`a_look_tells_its_step`](../formal/FerroLean/Src/FerroUIBase/StyleEdges.lean), [`shared_frames_are_the_same_without_a_condition`](../formal/FerroLean/Src/FerroUIBase/StyleSharingDeviation.lean), [`equal_to_upstream_where_no_repair_acts`](../formal/FerroLean/Src/FerroUIBase/StyleHandlerEquality.lean), [`what_is_read_is_what_is_answered`](../formal/FerroLean/Bindings/Avalonia/SharedAnswers.lean), [`without_the_version_another_key_answers`](../formal/FerroLean/Bindings/Avalonia/SharedAnswers.lean), [`plain_styles_cost_net_nothing`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`attach_crossings`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`attach_memory`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`StyleCalls`](../bindings/avalonia/native/src/managed_styles.rs), [`connect`](../bindings/avalonia/native/src/managed_styles.rs), [`ferro_avalonia_style_setters`](../bindings/avalonia/native/src/managed_styles.rs), [`ferro_avalonia_resource_answers`](../bindings/avalonia/native/src/managed_resources.rs), [`NativeStyles`](../bindings/avalonia/src/Avalonia.Base/Runtime/StylingEngineRuntime.cs), [`Give`](../bindings/avalonia/src/Avalonia.Base/Runtime/StylingEngineRuntime.cs), [`NativeResources`](../bindings/avalonia/src/Avalonia.Base/Runtime/ResourcesRuntime.cs), [`try_attach_instance`](../src/FerroUI.Base/styling/style_base.rs), [`insert_frame`](../src/FerroUI.Base/property_store/value_store.rs).
- **Tests:** [`TestStyles`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StyleTests.cs), [`TestStylesThatChange`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StyleTests.cs), [`TestResourcesAndThemes`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.styles.given_last`, `avalonia.styles.asked_again_after_a_failure`, `avalonia.styles.equal_frames_in_order`, `avalonia.styles.current_value_yields`, `avalonia.styles.shared_without_an_activator` in [contracts.json](../formal/contracts.json).
- **Open:** The laws and the vectors are about the engine in Rust; that .NET gives it the same styles is tested, not proven.

### Classes

Each side has the list of the classes of an element. The one of FerroUI takes the numbers of the names after a change.

- **Who has it:** .NET, FerroUI. **Who writes it:** .NET, FerroUI. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** a list of texts in .NET, the numbers of the names in FerroUI.
- **Planned:** numbers of names, read as a span; read in place, call; FerroUI has it.
- **Cost:**
  - Change a class that turns 3 values of a style on: 1 crossings, 0 bytes of .NET; planned 1 crossings, 0 bytes of .NET
- **Laws:** none yet.
- **Code:** [`NotifyChanged`](../bindings/avalonia/src/Avalonia.Base/Runtime/CollectionsAndDataRuntime.cs), [`ferro_avalonia_classes_set`](../bindings/avalonia/native/src/managed_reports.rs).
- **Tests:** [`TestControlsAndLayout`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.classes.sent_as_numbers` in [contracts.json](../formal/contracts.json).
- **Open:** one store, a reason to cross.

### Markup

FerroUI reads markup and builds its tree of nodes. It asks .NET for the types, and has .NET make the objects and set what is no property of FerroUI.

- **Who has it:** FerroUI. **Who writes it:** FerroUI. **Thread:** UI thread. **Kept alive by:** the process.
- **Form:** a tree of nodes in FerroUI, which has .NET make each object.
- **Planned:** a block of birth records for the elements, with type, parent and values; written in place, call; FerroUI has it.
- **Laws:** none yet.
- **Code:** [`ferro_avalonia_markup_build`](../bindings/avalonia/native/src/managed_markup.rs), [`MarkupCalls`](../bindings/avalonia/native/src/managed_markup.rs), [`MarkupHost`](../bindings/avalonia/src/Avalonia.Markup.Xaml/Runtime/MarkupHost.cs).
- **Tests:** [`TestXamlLoader`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.markup.net_makes_objects` in [contracts.json](../formal/contracts.json).

### Tree

FerroUI has the logical and the visual tree. .NET reads who is above an element and who is below it in the memory of the element each time a member is read, and goes through the trees so. It has a list of the children for a panel, and for others where somebody asked for one. Such a list gives its changes to FerroUI, and takes those FerroUI makes. What happens in a tree is told to a class that overrides the member for it, and to an element with a handler.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** weak references of an element to those above it, and lists of those below it with a version; a list of .NET gives and takes changes as ranges.
- **Planned:** the same, and the lists of .NET are views of those of FerroUI; read in place, call; FerroUI has it.
- **Cost:**
  - Attach 1,000 elements, a style with 2 plain values for each: 1,000 crossings, 8,000 bytes of .NET; planned 1 crossings, 0 bytes of .NET
- **Laws:** [`one_tree`](../formal/FerroLean/Bindings/Avalonia/OneTreeLaws.lean), [`places_alone_are_wrong`](../formal/FerroLean/Bindings/Avalonia/OneTreeLaws.lean), [`two_may_be_one_too_many`](../formal/FerroLean/Bindings/Avalonia/OneTreeLaws.lean), [`a_change_in_between_is_missed`](../formal/FerroLean/Bindings/Avalonia/OneTreeLaws.lean), [`kept_as_long_as_its_owner`](../formal/FerroLean/Bindings/Avalonia/TakenObjects.lean), [`parts_of_what_is_not_shown_are_lost`](../formal/FerroLean/Bindings/Avalonia/TakenObjects.lean), [`the_count_is_the_number_of_marks`](../formal/FerroLean/Bindings/Avalonia/ElementsThatLeft.lean), [`a_mark_seen_is_not_a_mark_taken`](../formal/FerroLean/Bindings/Avalonia/ElementsThatLeft.lean), [`the_view_is_the_list`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`a_view_written_later_is_of_the_old_items`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`the_same_version_is_the_same_list`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`a_walk_is_the_order_of_the_tree`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`an_old_address_finds_no_other`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`a_bare_address_finds_another`](../formal/FerroLean/Bindings/Avalonia/TreesInPlace.lean), [`attach_crossings`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`attach_memory`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`TreePlaces`](../src/FerroUI.Base/language_binding.rs), [`ListView`](../src/FerroUI.Base/collections/ferro_list.rs), [`ferro_avalonia_above`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_find`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_distance`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_common`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_children`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_change`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_watch`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_tree_notify`](../bindings/avalonia/native/src/managed_trees.rs), [`ferro_avalonia_owner_of`](../bindings/avalonia/native/src/managed_trees.rs), [`unleave`](../bindings/avalonia/native/src/records.rs), [`Above`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs), [`Walk`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs), [`ChildrenLink`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs), [`Told`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs), [`Around`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs).
- **Tests:** [`TestVisualTreeAndPanelOps`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestWalksWhileTheTreeChanges`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestManyChildren`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs), [`TestAChildIsOneValue`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestShownStaysWithoutHolders`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/StateTests.cs), [`TestPeersAndWalks`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/AutomationTests.cs).
- **Source contracts:** `avalonia.tree.read_in_place`, `avalonia.tree.shown_with_the_change`, `avalonia.tree.version_is_compared`, `avalonia.tree.changed_with_one_call`, `avalonia.tree.told_to_a_list_that_follows`, `avalonia.tree.second_list`, `avalonia.tree.told_by_place_if_next`, `avalonia.tree.read_after_more_than_given`, `avalonia.tree.owner_is_asked_for`, `avalonia.tree.mark_is_taken_once` in [contracts.json](../formal/contracts.json).
- **Open:** The children of a panel are a list of .NET beside the one of FerroUI, with a reference for each: 8 bytes. Elements that are added one at a time cross once each.

### Items

The items belong to the application. FerroUI decides which are shown, and asks .NET for a container when one comes into view and when one leaves.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** FerroUI has tokens; containers by handle.
- **Cost:**
  - Scroll 10 rows with 4 bindings into view: 60 crossings, 4,000 bytes of .NET; planned 40 crossings, 0 bytes of .NET
- **Laws:** none yet.
- **Code:** [`needs_container_slot`](../bindings/avalonia/native/src/managed.rs), [`ferro_avalonia_items_changed`](../bindings/avalonia/native/src/managed.rs), [`ElementPrepareContainer`](../bindings/avalonia/src/Avalonia.Controls/Runtime/ControlsRuntime.cs).
- **Tests:** [`TestVirtualizingItemsControl`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.items.containers_are_asked_for` in [contracts.json](../formal/contracts.json).
- **Open:** Four calls of .NET for a row that comes into view; one with all rows is not designed. The budgets count 22 calls and 9 calls of .NET for a row that takes another item (22 December 2026), and the model has a part of them.

### Selection

FerroUI has the selection of a control and of a model. .NET asks it, and is told the indexes of what came and what went. FerroUI counts the updates of a control, and tells the end of the outermost one where something in .NET waits for it.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** the model of FerroUI; what changed is told as indexes, and the end of an update where something waits for it.
- **Planned:** ranges of indexes, read as a span; read in place, call, call of .NET; FerroUI has it.
- **Laws:** [`an_end_told_once_is_enough`](../formal/FerroLean/Bindings/Avalonia/ToldWhenHeard.lean), [`an_update_nobody_asks_about_is_not_told`](../formal/FerroLean/Bindings/Avalonia/ToldWhenHeard.lean), [`a_value_waits_for_the_outermost_end`](../formal/FerroLean/Bindings/Avalonia/ToldWhenHeard.lean).
- **Code:** [`tell`](../bindings/avalonia/native/src/managed_selection.rs), [`updates`](../bindings/avalonia/native/src/records.rs), [`SelectionPeer`](../bindings/avalonia/src/Avalonia.Controls/Runtime/SelectionModelRuntime.cs).
- **Tests:** [`TestNotifications`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.selection.told_as_indexes`, `avalonia.selection.told_at_the_outermost_end`, `avalonia.selection.told_where_something_waits` in [contracts.json](../formal/contracts.json).
- **Open:** Selecting an item nobody in .NET hears of is one call. Where somebody does, or has asked for the list of the selected items, .NET is called back, reads what it needs and searches that list for what left it.

### Input

FerroUI routes an event once, and tells the .NET objects on the route that have a handler or an override. All of them see one struct. The handler of a menu is FerroUI's, which asks .NET for the members a class overrides.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** the call.
- **Form:** one event struct for a route.
- **Laws:** [`a_bit_for_each_member`](../formal/FerroLean/Bindings/Avalonia/MenuHandlers.lean), [`overridden_it_runs_once`](../formal/FerroLean/Bindings/Avalonia/MenuHandlers.lean), [`detached_nothing_holds_itself`](../formal/FerroLean/Bindings/Avalonia/MenuHandlers.lean), [`attached_the_two_hold_each_other`](../formal/FerroLean/Bindings/Avalonia/MenuHandlers.lean), [`an_action_is_freed_once`](../formal/FerroLean/Bindings/Avalonia/MenuHandlers.lean).
- **Code:** [`ferro_avalonia_hears`](../bindings/avalonia/native/src/managed_input.rs), [`InputEvent`](../bindings/avalonia/native/src/managed_events.rs), [`FerroInputEvent`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroManagedCalls.g.cs), [`Overridden`](../bindings/avalonia/native/src/members_menus.rs), [`Given`](../bindings/avalonia/native/src/members_menus.rs).
- **Tests:** [`TestInputReachesElements`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestEventsOfControls`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs), [`TestHandlersOfMenus`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.input.only_for_handlers`, `avalonia.input.an_overridden_member_has_a_bit` in [contracts.json](../formal/contracts.json).

### Events of FerroUI

Events of FerroUI with a .NET handler come through one function, which gets the handler with the call; it is freed with its subscription, or with its object. An event of an element is connected with its first handler, or where a class overrides what it is told by.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** a strong reference.
- **Form:** a handle of the delegate for each subscription, freed with it; connected with the first handler.
- **Planned:** in the .NET object of the sender; call of .NET, call; .NET has it.
- **Laws:** [`told_from_the_first_handler`](../formal/FerroLean/Bindings/Avalonia/ToldWhenHeard.lean), [`nobody_is_called`](../formal/FerroLean/Bindings/Avalonia/ToldWhenHeard.lean).
- **Code:** [`FerroDispatcher`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs), [`connect_signal`](../bindings/avalonia/native/src/managed_events.rs).
- **Tests:** [`TestSingleDispatcher`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.events_of_ferroui.freed_with_its_subscription`, `avalonia.events_of_ferroui.once_for_the_first_handler`, `avalonia.events_of_ferroui.connected_where_a_class_overrides` in [contracts.json](../formal/contracts.json).
- **Open:** no strong handle.

### Layout Overrides

FerroUI measures and arranges. It calls .NET only for a class of the application that overrides a member of the layout, which .NET tells once for the class.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** a slot of the virtual table; what a class overrides is told once.
- **Cost:**
  - Lay out 1,000 elements, 10 with overrides and 5 children each: 120 crossings, 0 bytes of .NET; planned 120 crossings, 0 bytes of .NET
- **Laws:** [`a_call_leaves_the_older_ones`](../formal/FerroLean/Src/FerroUIBase/RefusedCalls.lean), [`a_call_hears_its_first`](../formal/FerroLean/Src/FerroUIBase/RefusedCalls.lean), [`the_newest_is_kept`](../formal/FerroLean/Src/FerroUIBase/RefusedCalls.lean), [`a_mark_is_heard_by_the_wrong_call`](../formal/FerroLean/Src/FerroUIBase/RefusedCalls.lean), [`a_call_throws_its_own`](../formal/FerroLean/Bindings/Avalonia/Refusals.lean), [`one_place_is_thrown_too_late`](../formal/FerroLean/Bindings/Avalonia/Refusals.lean), [`layout_crosses_for_overrides_only`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`measure_slot`](../bindings/avalonia/native/src/managed.rs), [`arrange_slot`](../bindings/avalonia/native/src/managed.rs), [`ferro_avalonia_class_hooks`](../bindings/avalonia/native/src/managed.rs), [`SetHooks`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroClasses.cs), [`OverriddenMembers`](../bindings/avalonia/src/Avalonia.Base/Runtime/ObjectsRuntime.cs).
- **Tests:** [`TestForeignControl`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestExceptionsBelowCalls`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.layout_overrides.call_back`, `avalonia.layout_overrides.told_for_the_next_object`, `avalonia.layout_overrides.refused_in_its_own_call`, `avalonia.layout_overrides.thrown_by_its_own_call` in [contracts.json](../formal/contracts.json).
- **Open:** A second measure with the same size still calls .NET; the size may be compared first.

### Layout Results

Bounds and sizes are in the element of FerroUI. .NET reads them there, after FerroUI has taken what was written. A change of the bounds is told where somebody hears it.

- **Who has it:** FerroUI. **Who writes it:** FerroUI. **Thread:** UI thread. **Kept alive by:** its owner in FerroUI.
- **Form:** fields of the object, whose places FerroUI tells once.
- **Planned:** columns of the record; read in place, set of changes; FerroUI has it.
- **Cost:**
  - Read the bounds of an element: 0 crossings, 0 bytes of .NET; planned 0 crossings, 0 bytes of .NET
- **Laws:** [`bounds_cost_no_call`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`ferro_avalonia_layout_places`](../bindings/avalonia/native/src/managed.rs), [`LayoutPlaces`](../src/FerroUI.Base/layout/layoutable.rs), [`DesiredSize`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroManagedCalls.g.cs).
- **Tests:** [`TestControlsAndLayout`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.layout_results.read_in_place` in [contracts.json](../formal/contracts.json).
- **Open:** proven.

### Drawing

A class that overrides Render draws into the recording of FerroUI while the call runs: each operation is a record, and they go with one call. One that names an object goes at once. A custom operation gets the canvas of the frame.

- **Who has it:** FerroUI. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** the call.
- **Form:** a record of the ring for each operation, the canvas of the frame for custom drawing.
- **Laws:** [`records_run_in_the_order_they_were_written`](../formal/FerroLean/Bindings/Avalonia/CommandRing.lean), [`after_a_flush_nothing_waits`](../formal/FerroLean/Bindings/Avalonia/CommandRing.lean).
- **Code:** [`run_managed_render`](../bindings/avalonia/native/src/custom_draw.rs), [`FerroDrawRecord`](../bindings/avalonia/native/src/drawing.rs), [`draw`](../bindings/avalonia/native/src/drawing.rs), [`FerroDrawingContext`](../bindings/avalonia/src/Avalonia.Base/Runtime/DrawingRuntime.cs).
- **Tests:** [`TestForeignControl`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestSpans`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.drawing.context_lives_for_the_call`, `avalonia.drawing.an_object_goes_at_once` in [contracts.json](../formal/contracts.json).
- **Open:** An operation with the handle of an object is a call of its own, because the object may change after it; text is always one. The records are not measured.

### Media

Brushes, geometries, pens and effects are objects of FerroUI. .NET has a counted handle of each, and sends what they are made of. A visual or a brush of the composition knows its object of .NET weakly, so that there is one of each. A picture an application drew with its own graphics comes by the handle the platform has for it, never by its pixels.

- **Who has it:** FerroUI. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** a counted handle of .NET.
- **Form:** counted handles.
- **Laws:** [`one_object_for_one`](../formal/FerroLean/Bindings/Avalonia/KnownObjects.lean), [`one_that_is_not_told_has_a_second`](../formal/FerroLean/Bindings/Avalonia/KnownObjects.lean), [`freed_as_often_as_given`](../formal/FerroLean/Bindings/Avalonia/KnownObjects.lean), [`one_that_fails_may_forget`](../formal/FerroLean/Bindings/Avalonia/KnownObjects.lean), [`every_plane_has_its_number`](../formal/FerroLean/Bindings/Avalonia/PicturesOfCards.lean), [`a_short_list_is_refused`](../formal/FerroLean/Bindings/Avalonia/PicturesOfCards.lean), [`told_once_as_it_ended`](../formal/FerroLean/Bindings/Avalonia/PicturesOfCards.lean), [`a_frame_has_its_texture_and_context`](../formal/FerroLean/Bindings/Avalonia/FramesOfTextures.lean), [`without_the_hold_it_is_drawn_into_nothing`](../formal/FerroLean/Bindings/Avalonia/FramesOfTextures.lean), [`nothing_holds_itself`](../formal/FerroLean/Bindings/Avalonia/FramesOfTextures.lean).
- **Code:** [`ferro_avalonia_set_parts`](../bindings/avalonia/native/src/managed_media.rs), [`NativeMedia`](../bindings/avalonia/src/Avalonia.Base/Runtime/MediaRuntime.cs), [`ferro_avalonia_known_as`](../bindings/avalonia/native/src/members_composition.rs), [`FerroKnown`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroKnown.cs), [`Own`](../bindings/avalonia/native/src/members_handlers.rs), [`planes`](../bindings/avalonia/native/src/members_interop.rs), [`Frame`](../bindings/avalonia/native/src/members_opengl.rs).
- **Tests:** [`TestPrimitivesAndBrushes`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestMediaTransformsAndBitmaps`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestVisualsOfComposition`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestHandlersOfComposition`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.media.parts_by_handle`, `avalonia.media.new_object_is_told`, `avalonia.media.freed_by_its_owner`, `avalonia.media.every_plane_has_its_number`, `avalonia.media.a_frame_has_its_texture` in [contracts.json](../formal/contracts.json).

### Pixels

The pixels of a bitmap or a rendered frame are in the memory of FerroUI. .NET locks them and reads or writes them there.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** a counted handle of .NET.
- **Form:** rows of bytes, read as a span or copied into a buffer of .NET.
- **Laws:** none yet.
- **Code:** [`ferro_avalonia_bitmap_copy_pixels`](../bindings/avalonia/native/src/members_bitmaps.rs), [`ferro_avalonia_writeable_bitmap_lock`](../bindings/avalonia/native/src/members_bitmaps.rs).
- **Tests:** [`TestHeadlessCaptureAndInput`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestMediaTransformsAndBitmaps`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.pixels.locked_in_place` in [contracts.json](../formal/contracts.json).
- **Open:** proven.

### Text

FerroUI formats, measures and draws text. .NET describes the characters and the runs, and has the number of what was made.

- **Who has it:** FerroUI. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** a counted handle of .NET.
- **Form:** characters and runs, pinned while they are read.
- **Laws:** none yet.
- **Code:** [`ferro_avalonia_text_create`](../bindings/avalonia/native/src/managed_text.rs), [`TextLayout`](../bindings/avalonia/src/Avalonia.Base/Runtime/TextRuntime.cs).
- **Tests:** [`TestInlinesAndMultiBindingInpc`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.text.pinned_for_the_call` in [contracts.json](../formal/contracts.json).

### Dispatcher

A job of .NET stays in .NET. It has a turn in the queue of FerroUI, and runs when that comes. Where the last thing in the queue is a turn of the same priority, one more is written as a number, without a call; and while the next one is a turn of the same priority again, .NET runs it at once.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** any thread. **Kept alive by:** the process.
- **Form:** a turn in the queue of FerroUI for each job; turns that come one after the other are one item with a number, in an atomic word.
- **Laws:** [`the_same_jobs_run`](../formal/FerroLean/Bindings/Avalonia/JoinedTurns.lean), [`one_less_is_the_next_turn`](../formal/FerroLean/Bindings/Avalonia/JoinedTurns.lean), [`joined_across_a_job_it_is_too_early`](../formal/FerroLean/Bindings/Avalonia/JoinedTurns.lean), [`no_job_is_forgotten`](../formal/FerroLean/Bindings/Avalonia/TurnsWait.lean), [`without_another_turn_one_is_forgotten`](../formal/FerroLean/Bindings/Avalonia/TurnsWait.lean), [`what_was_asked_last_is_done`](../formal/FerroLean/Bindings/Avalonia/TimersAsked.lean), [`no_tick_from_before`](../formal/FerroLean/Bindings/Avalonia/TimersAsked.lean), [`left_there_a_stopped_timer_runs`](../formal/FerroLean/Bindings/Avalonia/TimersAsked.lean), [`one_call_for_a_row`](../formal/FerroLean/Bindings/Avalonia/JoinedTurns.lean), [`many_are_one_job`](../formal/FerroLean/Bindings/Avalonia/TimersAsked.lean).
- **Code:** [`FerroJobs`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroJobs.cs), [`Place`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroJobs.cs), [`GoesOn`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroJobs.cs), [`close_turns`](../src/FerroUI.Base/threading/dispatcher_priority_queue.rs), [`FerroJobQueue`](../bindings/avalonia/src/Avalonia.Base/Runtime/ThreadingRuntime.cs).
- **Tests:** [`TestThreading`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs), [`TestOneQueue`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.dispatcher.job_stays_in_net`, `avalonia.dispatcher.joined_at_the_same_priority`, `avalonia.dispatcher.one_more_is_written`, `avalonia.dispatcher.closed_by_what_comes_after`, `avalonia.dispatcher.next_one_at_once`, `avalonia.dispatcher.first_of_its_priority`, `avalonia.dispatcher.a_turn_is_given_again`, `avalonia.dispatcher.turns_wait_and_come_back`, `avalonia.dispatcher.asked_last_is_done`, `avalonia.dispatcher.asked_there_is_first`, `avalonia.dispatcher.taken_back_on_its_thread`, `avalonia.dispatcher.one_job_for_many` in [contracts.json](../formal/contracts.json).

### Release

The thread of the finalizers may not call FerroUI, which belongs to the UI thread. It puts the handles of the elements that are gone down in FerroUI and does not wait. The UI thread takes all of them back in one pass when it makes objects or runs jobs the next time, or with a job of its own.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** any thread. **Kept alive by:** the process.
- **Form:** a queue, 64 handles for a call.
- **Planned:** one number for an island; call; .NET has it.
- **Cost:**
  - Drop 1,000 elements: 17 crossings, 0 bytes of .NET; planned 2 crossings, 0 bytes of .NET
- **Laws:** [`collector_work_for_elements`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`ferro_avalonia_release_later`](../bindings/avalonia/native/src/managed_released.rs), [`take_back`](../bindings/avalonia/native/src/managed_released.rs), [`Look`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroElements.cs).
- **Tests:** [`TestRound3Regressions`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestElementsThatLeft`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.release.in_one_pass` in [contracts.json](../formal/contracts.json).

### Object of an Element

Every element of .NET has a .NET object, and a weak handle, but no finalizer: after a collection there is one look over those it may have taken, and what FerroUI has for an object is given back once its memory is gone. Both sides have a record for it, which an element names by a number: the weak handle, what is heard, and what was written. A class of a crate beside the controls gets the next number of a class when its crate is asked for first.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** a record of 64 bytes with the number of the handle, which the element knows; made by 64 for a call.
- **Planned:** the same record, with the island and the place in it; who names an element names its record; written in place; FerroUI has it.
- **Cost:**
  - Make 1,000 elements: 16 crossings, 144,000 bytes of .NET; planned 1 crossings, 58,000 bytes of .NET
- **Laws:** [`a_number_finds_no_record_of_another`](../formal/FerroLean/Bindings/Avalonia/RecordNumbers.lean), [`an_address_does_not_say_who_it_was`](../formal/FerroLean/Bindings/Avalonia/RecordNumbers.lean), [`a_late_release_takes_the_record_of_the_next_object`](../formal/FerroLean/Bindings/Avalonia/RecordOwner.lean), [`the_last_object_keeps_its_record`](../formal/FerroLean/Bindings/Avalonia/RecordOwner.lean), [`islands_keep_what_the_official_packages_keep`](../formal/FerroLean/Bindings/Avalonia/Islands.lean), [`every_tree_has_its_islands`](../formal/FerroLean/Bindings/Avalonia/Islands.lean), [`smaller_islands_lose_objects`](../formal/FerroLean/Bindings/Avalonia/Islands.lean), [`a_reference_must_not_join`](../formal/FerroLean/Bindings/Avalonia/Islands.lean), [`names_by_record_survive_a_move`](../formal/FerroLean/Bindings/Avalonia/Islands.lean), [`an_owner_that_asks_outlives_its_object`](../formal/FerroLean/Bindings/Avalonia/FinalizerOwner.lean), [`an_owner_ends_with_the_next_collection`](../formal/FerroLean/Bindings/Avalonia/FinalizerOwner.lean), [`a_look_gives_back_what_its_collection_took`](../formal/FerroLean/Bindings/Avalonia/FinalizerOwner.lean), [`a_number_is_one_member`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`a_table_written_twice_answers_for_another`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`an_override_reaches_the_platform`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`what_is_not_overridden_is_of_ferroui`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`a_peer_without_an_object_is_of_ferroui`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`the_table_of_the_object_never_ends`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`a_change_is_heard_once`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`without_the_mark_twice_with_one_that_stays_never`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`an_object_is_told_once`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`a_second_subscription_tells_twice`](../formal/FerroLean/Bindings/Avalonia/PeerTables.lean), [`an_object_has_its_own_class`](../formal/FerroLean/Bindings/Avalonia/ValuesByPlace.lean), [`kept_memory_of_elements`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean), [`collector_work_for_elements`](../formal/FerroLean/Bindings/Avalonia/OperationLaws.lean).
- **Code:** [`Record`](../bindings/avalonia/native/src/records.rs), [`take_record`](../bindings/avalonia/native/src/records.rs), [`forget`](../bindings/avalonia/native/src/managed.rs), [`FerroElements`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroElements.cs), [`FerroRecord`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroChanges.cs), [`ferro_avalonia_make`](../bindings/avalonia/native/src/managed.rs), [`Make`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroClasses.cs), [`ferro_avalonia_type_beside`](../bindings/avalonia/native/src/beside.rs), [`CreateNativeFerroHandle`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs), [`PeerCalls`](../bindings/avalonia/native/src/managed_automation.rs), [`ferro_avalonia_peer_base`](../bindings/avalonia/native/src/managed_automation.rs), [`tell_changes`](../bindings/avalonia/native/src/managed_automation.rs), [`FerroHandle`](../bindings/avalonia/src/Avalonia.Controls/Runtime/AutomationPeersRuntime.cs).
- **Tests:** [`TestBuiltPartsLive`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs), [`TestPeersAndWalks`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/AutomationTests.cs).
- **Source contracts:** `avalonia.object_of_an_element.found_by_number`, `avalonia.object_of_an_element.goes_with_the_last_handle`, `avalonia.object_of_an_element.release_asks_for_its_record`, `avalonia.object_of_an_element.weak_handle`, `avalonia.object_of_an_element.finalizer`, `avalonia.object_of_an_element.look`, `avalonia.object_of_an_element.a_base_is_of_the_class`, `avalonia.object_of_an_element.a_change_of_net_is_marked`, `avalonia.object_of_an_element.one_place_for_who_is_told`, `avalonia.object_of_an_element.a_number_for_one_class` in [contracts.json](../formal/contracts.json).
- **Open:** light.

### Start-Up

The library gives the addresses of its functions, the sizes and offsets of what is shared, and a fingerprint. Code generated for another library does not start.

- **Who has it:** FerroUI. **Who writes it:** FerroUI. **Thread:** UI thread. **Kept alive by:** the process.
- **Form:** a table of addresses, read once.
- **Laws:** none yet.
- **Code:** [`ferro_avalonia_bound`](../bindings/avalonia/native/src/bound.rs), [`FerroBound`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroBound.cs).
- **Tests:** [`TestNativeCapabilities`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.start_up.fingerprint` in [contracts.json](../formal/contracts.json).
- **Open:** proven.

### Signals

A table of numbers that both sides read and write with atomic instructions, with a bit for each that changed.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** any thread. **Kept alive by:** the process.
- **Form:** columns of 64 bits with bits for what changed.
- **Laws:** none yet.
- **Code:** [`FerroSignalTable`](../src/FerroUI.CApi/signals.rs), [`FerroSharedSignals`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroSharedMemory.cs).
- **Tests:** [`TestSharedSignals`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.signals.atomic_words` in [contracts.json](../formal/contracts.json).
- **Open:** proven.

### Ring of Drawings

What a drawing draws waits as records in a buffer and goes with one call. Nothing else waits there.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** the process.
- **Form:** records of 72 bytes and more.
- **Laws:** [`records_run_in_the_order_they_were_written`](../formal/FerroLean/Bindings/Avalonia/CommandRing.lean), [`after_a_flush_nothing_waits`](../formal/FerroLean/Bindings/Avalonia/CommandRing.lean), [`a_call_that_does_not_send_passes_the_records`](../formal/FerroLean/Bindings/Avalonia/CommandRing.lean).
- **Code:** [`ferro_avalonia_ring_flush`](../bindings/avalonia/native/src/ring.rs), [`FerroSharedRing`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroSharedMemory.cs).
- **Tests:** [`TestSharedRing`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.ring_of_drawings.copied_before_it_runs` in [contracts.json](../formal/contracts.json).
- **Open:** The bytes are copied before they are drawn, so that a brush that asks .NET can add new ones.

### Frames

A whole tree can be described as records in a buffer of .NET. FerroUI compares it with what is there and changes only the difference.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** the call.
- **Form:** records of 8 bytes and more.
- **Laws:** none yet.
- **Code:** [`FerroSharedFrameBuffer`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs).
- **Tests:** [`TestSharedFrameBuffer`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestFramesShowWhatIsDescribed`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.frames.one_commit` in [contracts.json](../formal/contracts.json).

### Culture

The conventions for numbers and dates of .NET are sent once, and again when the user changes them.

- **Who has it:** .NET. **Who writes it:** .NET. **Thread:** UI thread. **Kept alive by:** the process.
- **Form:** a struct of texts, sent when it changes.
- **Laws:** none yet.
- **Code:** [`ferro_avalonia_set_culture`](../bindings/avalonia/native/src/managed_culture.rs), [`FerroCulture`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroCulture.cs).
- **Tests:** [`TestConverters`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs).
- **Source contracts:** `avalonia.culture.sent_as_a_whole` in [contracts.json](../formal/contracts.json).

### Popups

FerroUI opens, places and closes what is shown beside its place in the tree, and tells .NET. Who waits for the end of a dialog hears it once, after what the dialog itself does. A window can have a platform in .NET, which FerroUI asks for its cursor, its decorations, its insets and its input pane.

- **Who has it:** FerroUI. **Who writes it:** FerroUI, .NET. **Thread:** UI thread. **Kept alive by:** .NET; FerroUI has a weak handle.
- **Form:** told when they open and close.
- **Laws:** [`the_end_calls_everybody_once`](../formal/FerroLean/Bindings/Avalonia/DialogEnds.lean), [`who_asks_late_is_called_at_once`](../formal/FerroLean/Bindings/Avalonia/DialogEnds.lean), [`one_place_loses_who_waits`](../formal/FerroLean/Bindings/Avalonia/DialogEnds.lean), [`the_first_platform_stays`](../formal/FerroLean/Bindings/Avalonia/WindowPlatforms.lean), [`without_insets_nobody_hears`](../formal/FerroLean/Bindings/Avalonia/WindowPlatforms.lean), [`nothing_holds_the_window`](../formal/FerroLean/Bindings/Avalonia/WindowPlatforms.lean).
- **Code:** [`connect_popup`](../bindings/avalonia/native/src/managed_popups.rs), [`ferro_avalonia_layer`](../bindings/avalonia/native/src/managed_popups.rs), [`FlyoutBase`](../bindings/avalonia/src/Avalonia.Controls/Runtime/ScrollBarAndFlyoutRuntime.cs), [`NetPlatform`](../bindings/avalonia/native/src/members_windows.rs).
- **Tests:** [`TestPopupsOpen`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs), [`TestLayers`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/ServiceTests.cs), [`TestPlatformOfAnApplication`](../bindings/avalonia/tests/FerroUI.Avalonia.Tests/Program.cs).
- **Source contracts:** `avalonia.popups.told_when_it_opens`, `avalonia.popups.who_waits_comes_after_who_is_there`, `avalonia.popups.the_first_platform_stays` in [contracts.json](../formal/contracts.json).

## Lifetimes

Nothing may be freed while it is held, and what nobody holds is freed after at most 2 turns of the collector and the dispatcher ([`counts_return`](../formal/FerroLean/Bindings/Avalonia/LifetimeRules.lean)). What breaks this today is named.

| Memory | Held by | Bytes | How it ends, and where | Breaks |
| --- | --- | --- | --- | --- |
| Element of FerroUI | its .NET object by a counted handle, its parent | 1,024 in FerroUI | added to a parent (UI thread, [`ferro_avalonia_tree_change`](../bindings/avalonia/native/src/managed_trees.rs)); its memory is gone, and the look after the collection queues the handle (any thread, [`Look`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroElements.cs)); all that wait are taken back in one pass (UI thread, [`take_back`](../bindings/avalonia/native/src/managed_released.rs)) |  |
| .NET object of an element | the application, the children of a panel, the element that shows it | 144 in .NET | the last reference goes (UI thread, [`LetGo`](../bindings/avalonia/src/Avalonia.Base/Runtime/TreesRuntime.cs)); collected; FerroUI keeps only a weak handle (any thread, [`CreateNativeFerroHandle`](../bindings/avalonia/src/Avalonia.Base/Runtime/AvaloniaObjectRuntime.cs)) |  |
| Weak handle | FerroUI, the forms of objects its object kept | 8 in the runtime, for ever | the object is released (UI thread, [`take_back`](../bindings/avalonia/native/src/managed_released.rs)); waits for the next object, and is never given back (UI thread, [`ferro_avalonia_unused_weak`](../bindings/avalonia/native/src/managed_released.rs)) |  |
| Record of an element | the element, by its number; the list of changes may name it | 64 in FerroUI, for ever | the .NET object is released (UI thread, [`take_record`](../bindings/avalonia/native/src/records.rs)); waits for the next element, and is never given back (UI thread, [`give_record`](../bindings/avalonia/native/src/records.rs)) |  |
| Place of an object that is a value | the copies of its form in FerroUI | 16 in .NET, 24 in FerroUI | the last copy goes (UI thread, [`free`](../bindings/avalonia/native/src/managed_object.rs)); the list is taken (UI thread, [`TakeAll`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroHeld.cs)) |  |
| Source of values | the store of its object | not counted | ended, or its object is gone (UI thread, [`ferro_avalonia_store_end`](../bindings/avalonia/native/src/store.rs)); freed; its number waits for the next sweep (UI thread, [`is_gone`](../bindings/avalonia/native/src/store.rs)) |  |
| Handler of an event of FerroUI | a static table of .NET | 16 in .NET | disposed (any thread, [`Unsubscribe`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs)); FerroUI forgets it, the number is free (UI thread, [`Unsubscribe`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroFrameAndDispatcher.cs)) |  |
| Template of .NET | the .NET object by a counted handle, the controls that have it | 8 of its weak handle for ever | the finalizer gives the handle back (any thread, [`TemplateId`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroElementBridge.cs)); the last control lets go; its weak handle waits for the next object (UI thread, [`ManagedTemplate`](../bindings/avalonia/native/src/managed.rs)) |  |
| Binding expression | its target, as long as the store has its source | not counted | disposed, replaced, or its style left (UI thread, [`BoundValues`](../bindings/avalonia/native/src/managed_binding.rs)); collected, as any object of .NET (any thread) |  |
| Values of a style at an element | the element, or all elements that share them | nothing in .NET, not counted in FerroUI | the element leaves the tree, or the style goes (UI thread, [`remove_frames_where`](../src/FerroUI.Base/property_store/value_store.rs)); freed with the last element that has them (UI thread, [`remove_frames_where`](../src/FerroUI.Base/property_store/value_store.rs)) |  |
| Formatted text | its .NET object | not counted | the finalizer gives the handle back (any thread, [`FerroOwned`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroBound.cs)); released (UI thread, [`give_back`](../src/FerroUI.CApi.Base/opaque.rs)) |  |
| Bitmap | its .NET object, the drawings that show it | 4 for each pixel in FerroUI | disposed (any thread, [`Release`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroBound.cs)); or the finalizer queues the handle (any thread, [`FerroOwned`](../bindings/avalonia/src/FerroUI.Avalonia.Interop/FerroBound.cs)); released; drawings keep the pixels they show (UI thread, [`take_back`](../bindings/avalonia/native/src/managed_released.rs)) |  |
| Context of a drawing | the call of Render | not counted | Render returns or throws (UI thread, [`run_managed_render`](../bindings/avalonia/native/src/custom_draw.rs)); the guard takes the token back (UI thread, [`DrawFrameGuard`](../bindings/avalonia/native/src/custom_draw.rs)) |  |

Who holds whom:

```mermaid
flowchart LR
  app["Application"]:::outside
  object[".NET object of an element"]:::net
  kept["Objects that are values"]:::net
  finalizer["Look after a collection, and queue"]:::net
  weak["Weak handle"]:::shared
  element["Element of FerroUI"]:::rust
  store["Its values, sources, frames"]:::rust
  form["Form of an object"]:::shared
  parent["Its parent"]:::rust
  app -->|"refers to"| object
  object -->|"keeps at a place"| kept
  finalizer -.->|"asks which objects are gone"| weak
  finalizer -->|"counted handle, given back by the UI thread"| element
  parent -->|"holds"| element
  element -->|"owns"| store
  store -->|"counts its copies"| form
  form -.->|"names the place, keeps nothing"| kept
  element -.->|"finds its object, keeps nothing"| weak
  form -.->|"names the holder"| weak
  weak -.->|"null when it is collected"| object
  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff
  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff
  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff
  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff
```

### Elements

```mermaid
stateDiagram-v2
  state "Element of FerroUI" as group0 {
    state "held by its .NET object" as s0_0
    state "in the tree as well" as s0_1
    state "handle in the queue" as s0_2
    state "freed" as s0_3
    [*] --> s0_0
    s0_0 --> s0_1: added to a parent
    s0_1 --> s0_0: removed
    s0_0 --> s0_2: its memory is gone, and the look after the collection queues the handle
    s0_2 --> s0_3: all that wait are taken back in one pass
  }
  state ".NET object of an element" as group1 {
    state "referred to" as s1_0
    state "nobody refers to it" as s1_1
    state "freed" as s1_2
    [*] --> s1_0
    s1_0 --> s1_1: the last reference goes
    s1_1 --> s1_2: collected, FerroUI keeps only a weak handle
  }
  state "Weak handle" as group2 {
    state "stands for the object" as s2_0
    state "stands for nothing, forms may name it" as s2_1
    state "freed" as s2_2
    [*] --> s2_0
    s2_0 --> s2_1: the object is released
    s2_1 --> s2_2: waits for the next object, and is never given back
  }
  state "Record of an element" as group3 {
    state "of an element" as s3_0
    state "empty, until another element has the handle" as s3_1
    state "freed" as s3_2
    [*] --> s3_0
    s3_0 --> s3_1: the .NET object is released
    s3_1 --> s3_2: waits for the next element, and is never given back
  }
```

### Values

```mermaid
stateDiagram-v2
  state "Place of an object that is a value" as group0 {
    state "copies in FerroUI" as s0_0
    state "form in the list" as s0_1
    state "freed" as s0_2
    [*] --> s0_0
    s0_0 --> s0_0: copied, or a copy dropped
    s0_0 --> s0_1: the last copy goes
    s0_1 --> s0_2: the list is taken
  }
  state "Source of values" as group1 {
    state "in the store" as s1_0
    state "store or object dropped it" as s1_1
    state "freed" as s1_2
    [*] --> s1_0
    s1_0 --> s1_1: ended, or its object is gone
    s1_1 --> s1_2: freed, its number waits for the next sweep
  }
  state "Values of a style at an element" as group2 {
    state "attached" as s2_0
    state "detached" as s2_1
    state "freed" as s2_2
    [*] --> s2_0
    s2_0 --> s2_1: the element leaves the tree, or the style goes
    s2_1 --> s2_2: freed with the last element that has them
  }
```

### Templates, Bindings and Handlers

```mermaid
stateDiagram-v2
  state "Handler of an event of FerroUI" as group0 {
    state "in the table" as s0_0
    state "taken out, its number reserved" as s0_1
    state "freed" as s0_2
    [*] --> s0_0
    s0_0 --> s0_1: disposed
    s0_1 --> s0_2: FerroUI forgets it, the number is free
  }
  state "Template of .NET" as group1 {
    state "used" as s1_0
    state "only controls have it, and build nothing" as s1_1
    state "freed" as s1_2
    [*] --> s1_0
    s1_0 --> s1_1: the finalizer gives the handle back
    s1_1 --> s1_2: the last control lets go, its weak handle waits for the next object
  }
  state "Binding expression" as group2 {
    state "runs" as s2_0
    state "nobody refers to it" as s2_1
    state "freed" as s2_2
    [*] --> s2_0
    s2_0 --> s2_1: disposed, replaced, or its style left
    s2_1 --> s2_2: collected, as any object of .NET
  }
```

### Text, Pictures and Drawing

```mermaid
stateDiagram-v2
  state "Formatted text" as group0 {
    state "held" as s0_0
    state "given back to its thread" as s0_1
    state "freed" as s0_2
    [*] --> s0_0
    s0_0 --> s0_1: the finalizer gives the handle back
    s0_1 --> s0_2: released
  }
  state "Bitmap" as group1 {
    state "held" as s1_0
    state "handle in the queue" as s1_1
    state "freed" as s1_2
    [*] --> s1_0
    s1_0 --> s1_1: disposed
    s1_0 --> s1_1: or the finalizer queues the handle
    s1_1 --> s1_2: released, drawings keep the pixels they show
  }
  state "Context of a drawing" as group2 {
    state "the call runs" as s2_0
    state "the call is over" as s2_1
    state "freed" as s2_2
    [*] --> s2_0
    s2_0 --> s2_1: Render returns or throws
    s2_1 --> s2_2: the guard takes the token back
  }
```

### Planned

```mermaid
stateDiagram-v2
  state "Island: the .NET objects of a connected tree" as group0 {
    state "referred to" as s0_0
    state "nobody refers to any member" as s0_1
    state "one number in the queue" as s0_2
    state "freed" as s0_3
    [*] --> s0_0
    s0_0 --> s0_0: a part leaves with an island of its own
    s0_0 --> s0_1: the last reference goes
    s0_1 --> s0_2: one finalizer
    s0_2 --> s0_3: all its elements are released
  }
  state "Weak handle of an island" as group1 {
    state "stands for the island" as s1_0
    state "forms are left" as s1_1
    state "no form is left" as s1_2
    state "freed" as s1_3
    [*] --> s1_0
    s1_0 --> s1_1: the island is released
    s1_1 --> s1_2: the last form is used up
    s1_2 --> s1_3: freed
  }
```

## Costs

Counted by the model; tests read the same numbers from [avalonia_budgets.json](../formal/avalonia_budgets.json). [FerroUI.Avalonia.Budgets](../bindings/avalonia/benchmarks/FerroUI.Avalonia.Budgets/README.md) counts the crossings and the bytes of a program that runs, and measures most of the times. An element that is added to a panel, and taken away with the others, is 1 call and 120 bytes there (22 December 2026).

| Operation |  | Calls | Calls of .NET | In place | Bytes copied | Bytes of .NET, short | Bytes of .NET, kept | Finalizers | Time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Make 1,000 elements | today | 16 | 0 | 2,000 | 0 | 0 | 144,000 | 0 | 247 us |
|  | plan | 1 | 0 | 3,000 | 0 | 0 | 58,000 | 0 | 104 us |
| Set a value nobody listens to | today | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 12.9 ns |
|  | plan | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 12.9 ns |
| Set a value a handler of .NET hears | today | 0 | 0 | 3 | 0 | 80 | 0 | 0 | 18.0 ns |
|  | plan | 0 | 0 | 3 | 0 | 80 | 0 | 0 | 18.0 ns |
| Read a value of the object | today | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 5.9 ns |
|  | plan | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 5.9 ns |
| Read a value that is inherited | today | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 5.8 ns |
|  | plan | 0 | 0 | 3 | 0 | 0 | 0 | 0 | 5.8 ns |
| The source of a binding changes | today | 0 | 0 | 3 | 0 | 80 | 0 | 0 | 92.0 ns |
|  | plan | 0 | 0 | 3 | 0 | 0 | 0 | 0 | not measured |
| Change a class that turns 3 values of a style on | today | 1 | 0 | 0 | 16 | 0 | 0 | 0 | not measured |
|  | plan | 1 | 0 | 0 | 4 | 0 | 0 | 0 | not measured |
| Attach 1,000 elements, a style with 2 plain values for each | today | 1,000 | 0 | 0 | 8,000 | 0 | 8,000 | 0 | not measured |
|  | plan | 1 | 0 | 2,000 | 0 | 0 | 0 | 0 | not measured |
| Lay out 1,000 elements, 10 with overrides and 5 children each | today | 100 | 20 | 0 | 3,040 | 0 | 0 | 0 | not measured |
|  | plan | 100 | 20 | 0 | 3,040 | 0 | 0 | 0 | not measured |
| Read the bounds of an element | today | 0 | 0 | 1 | 32 | 0 | 0 | 0 | not measured |
|  | plan | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 5.9 ns |
| Scroll 10 rows with 4 bindings into view | today | 10 | 50 | 120 | 720 | 4,000 | 0 | 0 | at least 4 us |
|  | plan | 0 | 40 | 150 | 0 | 0 | 0 | 0 | not measured |
| Drop 1,000 elements | today | 17 | 0 | 0 | 8,000 | 0 | 0 | 0 | not measured |
|  | plan | 2 | 0 | 0 | 0 | 0 | 0 | 0 | not measured |
| A frame with 100 writes nobody hears in a window of 100,000 elements | today | 2 | 0 | 300 | 0 | 0 | 0 | 0 | at least 1 us |
|  | plan | 2 | 0 | 300 | 0 | 0 | 0 | 0 | at least 1 us |

Weights, measured on an Apple M3 Pro, .NET 11, other builds running:

| What | Time | Measured with | When, last commit before |
| --- | --- | --- | --- |
| a call with a transition of the collector, for a function that does nothing else | 2.1 ns | the library | 2026-12-20 13:30, cc45e217e0 |
| a call without one | 1.4 ns | the library | 2026-12-20 13:30, cc45e217e0 |
| a value read that is not set | 4.0 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a value read that is set | 5.9 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a value read that is inherited | 5.8 ns | the library | 2026-12-22, performance-review.md |
| the bounds read by a call, before they were read in place | 11.8 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a value set that nobody hears | 12.9 ns | the library | 2026-12-20 15:10, 8c9016dead |
| an enumeration set | 8.0 ns | the library | 2026-12-22, performance-review.md |
| a value set that a listener hears | 18.0 ns | the library | 2026-12-22, performance-review.md |
| a brush set | 95.8 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a border made | 247.8 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a border made with five values | 359.7 ns | the library | 2026-12-20 15:10, 8c9016dead |
| a binding to a number, updated: 65 to 92 ns | 92.0 ns | the library | 2026-12-22, performance-review.md |
| a binding to a text, updated | 242.0 ns | the library | 2026-12-22, performance-review.md |
| a class that turns three values on or off | 206.0 ns | the library | 2026-12-22, performance-review.md |
| an element a style gives two values, attached and taken away, before FerroUI had the styles | 9,358.9 ns | the library | 2026-12-20 15:10, 8c9016dead |
| an element laid out again | 328.0 ns | the library | 2026-12-20 15:10, 8c9016dead |
| the object of FerroUI in a border | 81.0 ns | the library | 2026-12-20 12:31, 90cf82b7a8 |
| a border from a birth block, without the object of FerroUI | 23.0 ns | a model of it | 2026-12-20 13:30, cc45e217e0 |
| an object of .NET in an island, without FerroUI's element | 67.0 ns | a model of it | 2026-12-20 13:30, cc45e217e0 |
| the .NET object found by address, 350,000 elements | 20.5 ns | a model of it | 2026-12-20 13:30, cc45e217e0 |
| the same by a number in the element | 8.8 ns | a model of it | 2026-12-20 13:30, cc45e217e0 |

## What to Do Next

The steps that pay the debts, by what they save when a window as large as the wall of tiles is built: 352,000 elements with 5 values, of which 1 is an object, and 1 style with 2 values for each. Beside it: a frame of a list that scrolls by 10 rows with 4 bindings. Savings overlap, and are not to be added.

|  | What to do | Saves in the wall | Saves in a frame of the list | Less memory of .NET | Days | Pays | Note |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Step 3: one .NET object holds a connected tree | 35 ms |  | 30 MB | 5 | Object of an Element: light | The island is measured with a model. The collections, which are half of the time in which the wall is made, come on top. |
| 2 | Types of objects both sides know, so that a value has one property | 29 ms | 829.0 ns |  |  | Object Values: one store, Object Values: a reason to cross, Direct Properties: one store, Direct Properties: a reason to cross | One value that is an object is supposed for each element. |
| 3 | Step 4: blocks of new elements, links as numbers | 16 ms |  | 2 MB | 6 |  | After islands. Objects are made 64 with a call already, and their values need none. |
| 4 | Step 5: layout of closed kinds in columns | 13 ms |  |  | 10 |  | 49 against 11 ns for an element in the order of the tree, in Rust alone. |
| 5 | The classes of an element have one list, as numbers |  |  |  |  | Classes: one store, Classes: a reason to cross | FerroUI has the styles. A class still goes as a text and is in a list on both sides; a change takes one call. |
| 6 | Handlers lie in the .NET object of the sender |  |  |  |  | Events of FerroUI: no strong handle | Costs no time; a static table keeps what they refer to alive. |
| 7 | Laws for shared forms that have none |  |  |  |  | Layout Results: proven, Pixels: proven, Start-Up: proven, Signals: proven | Costs no time; the code may then leave checks out. |
