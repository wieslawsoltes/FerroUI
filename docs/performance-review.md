# Performance review

Where time goes from a call of .NET through the C ABI into the engine, layout and drawing, what is
slower than it should be, and the order in which it is changed. The comparison was measured on
24 December 2026 on an Apple M3 Pro, FerroUI.DotNet against the official packages 12.2.2. All goals and
what was measured for them are under [Goals](#goals-and-where-they-stand), the steps that led here under
[Done](#done), each with its own figures.

How to repeat it: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> compare`
runs the same program on both sets of packages in turns and adds the calls and the memory of each
operation. A factor says how many times as fast something is: 2x takes half the time, 0.5x twice the
time. What limits whole applications is in [performance-map.md](performance-map.md), the style
engine alone in [style-engine.md](style-engine.md), how the two sides share their state in
[dotnet-architecture.md](dotnet-architecture.md).

## Result

Of 118 operations 87 are faster than with the official packages, 3 the same, 28 slower (24 December 2026). On 21 December, before this
review, 25 of 62 were slower, the worst of them five times: selecting an item of a list took 2,456 ns instead of 453, a text by a binding 627
instead of 168. The list has 55 operations more since then, most of them small: reads of the tree, letters, bitmaps, timers. Of these most of the slower ones are.

- **What an application does** (a character typed, a button pressed, a list turned by the wheel, another tab) is 1.1x to 3.4x faster, to show elements and take
  them away 1.3x to 4.5x.
- **Small questions about the tree** are the slowest: the parent of an element takes 4 ns instead of 1, though without a call, whether the window is above an element 62 instead of 3, with one. What
  asks for one element after the other takes 0.16x to 0.36x. To make a bitmap, a brush or a run of letters takes 3 or 4 calls, 0.31x to 0.54x.
- **Making an element** has not reached the official packages: 0.59x by the least time, 0.71x on average, for 120 instead of 1,080 bytes. .NET has an object, a
  weak handle and an entry in a table for each, and FerroUI has the element.

The table has the least time of three turns of both programs, the slowest factor first. Times are for one thing (an element, a value, an item) of a thousand; a page, a window and
a popup are one thing. The machine did other work beside it, which both programs met in turns. Two operations are left out, the frames of a running animation: the program saw none of ours run, so there
is nothing to compare.

| Operation | Ours | Official | Factor | Calls into FerroUI | Bytes of .NET | Official |
|---|---:|---:|---|---:|---:|---:|
| brush: another color for all who paint with it | 9 ns | under 1 ns | below 0.1x, slower | 0 | 0 | 0 |
| walk: whether the window is above | 62 ns | 3 ns | 0.04x, slower | 1 | 0 | 0 |
| walk: what has two elements in it | 168 ns | 10 ns | 0.06x, slower | 1 | 0 | 0 |
| walk: the visual parent | 4 ns | 1 ns | 0.13x, slower | 0 | 0 | 0 |
| walk: the parent | 4 ns | 1 ns | 0.16x, slower | 0 | 0 | 0 |
| walk: down a page for the first time, for each control | 2,399 ns | 372 ns | 0.16x, slower | 20.9 | 752 | 508 |
| walk: the pointer is over it | 1 ns | under 1 ns | 0.2x, slower | 0 | 0 | 0 |
| walk: up to the window, all above | 104 ns | 25 ns | 0.24x, slower | 0 | 96 | 56 |
| walk: up to the window, by type | 70 ns | 17 ns | 0.24x, slower | 0 | 0 | 0 |
| read: what a scroll viewer shows | 2 ns | 1 ns | 0.29x, slower | 0 | 0 | 0 |
| start a timer again, and stop it | 418 ns | 127 ns | 0.3x, slower | 2 | 176 | 208 |
| bitmap: one that is made and given back | 152 ns | 47 ns | 0.31x, slower | 4 | 96 | 168 |
| walk: up to the window, by type in the logical tree | 36 ns | 13 ns | 0.36x, slower | 0 | 0 | 0 |
| bitmap: its pixels, held and given back | 98 ns | 37 ns | 0.37x, slower | 2 | 160 | 152 |
| brush: a new one | 213 ns | 78 ns | 0.37x, slower | 3 | 80 | 616 |
| animate: a transition that starts | 692 ns | 303 ns | 0.44x, slower | 2 | 0 | 928 |
| read: whether a button is pressed | 2 ns | 1 ns | 0.47x, slower | 0 | 0 | 0 |
| walk: effectively enabled | 1 ns | 1 ns | 0.5x, slower | 0 | 0 | 0 |
| glyphs: a run of ten | 164 ns | 88 ns | 0.54x, slower | 3 | 56 | 496 |
| post jobs of two priorities in turns, and run them | 218 ns | 126 ns | 0.58x, slower | 1.5 | 168 | 200 |
| text: the character at a point | 116 ns | 68 ns | 0.58x, slower | 1 | 0 | 0 |
| make an element | 94 ns | 56 ns | 0.59x, slower | 0 | 120 | 1,080 |
| a timer ticks | 317 ns | 192 ns | 0.61x, slower | 0 | 224 | 256 |
| await a job on the thread of the interface | 442 ns | 315 ns | 0.71x, slower | 4 | 488 | 552 |
| walk: effectively visible | 1 ns | 1 ns | 0.75x, slower | 0 | 0 | 0 |
| walk: down a window, by type | 11 ns | 9 ns | 0.79x, slower | 0 | 0 | 0 |
| draw: a line | 99 ns | 78 ns | 0.79x, slower | 0 | 0 | 5 |
| text: the place of a character | 317 ns | 292 ns | 0.92x, slower | 1 | 0 | 208 |
| lay out after all changed | 316 ns | 313 ns | 1.0x, the same | 0 | 0 | 312 |
| lay out a panel of an application after one of a hundred changed | 99 ns | 96 ns | 1.0x, the same | 1 | 0 | 123 |
| show a window and close it | 66,823 ns | 69,254 ns | 1.0x, the same | 18.2 | 3,928 | 123,774 |
| read a value that is set | 4 ns | 4 ns | 1.1x faster | 0 | 0 | 0 |
| lay out after one of a hundred changed | 103 ns | 118 ns | 1.1x faster | 0 | 0 | 130 |
| style: removed from the window | 370 ns | 389 ns | 1.1x faster | 0 | 0 | 432 |
| walk: down a page for the first time, by type, for each control | 92 ns | 100 ns | 1.1x faster | 0 | 0 | 0 |
| use: a press the window hears before and after the control | 6,533 ns | 7,219 ns | 1.1x faster | 4 | 256 | 5,540 |
| use: an expander opened and closed | 7,778 ns | 8,560 ns | 1.1x faster | 2 | 96 | 5,456 |
| draw: a transform for one rectangle | 157 ns | 174 ns | 1.1x faster | 0 | 0 | 12 |
| value: by a binding | 1,816 ns | 2,253 ns | 1.2x faster | 0 | 914 | 4,297 |
| value: by a template | 3,077 ns | 3,834 ns | 1.2x faster | 0 | 224 | 7,858 |
| local: cleared | 58 ns | 69 ns | 1.2x faster | 1 | 0 | 80 |
| walk: the children of an element | 6 ns | 7 ns | 1.2x faster | 0 | 48 | 56 |
| draw: a rectangle | 69 ns | 80 ns | 1.2x faster | 0 | 0 | 9 |
| a brush from the variant, at another one | 258 ns | 345 ns | 1.3x faster | 0 | 0 | 122 |
| a brush that is a resource, replaced | 154 ns | 200 ns | 1.3x faster | 0 | 0 | 120 |
| post jobs to the thread of the interface, and run them | 98 ns | 126 ns | 1.3x faster | 1 | 168 | 200 |
| detach: TextBlock | 717 ns | 897 ns | 1.3x faster | 0 | 18 | 827 |
| walk: down a window again, in the logical tree | 28 ns | 38 ns | 1.3x faster | 0 | 0 | 154 |
| use: a choice of the model turned | 4,654 ns | 5,871 ns | 1.3x faster | 3 | 136 | 4,560 |
| use: an item added to a list and removed | 52,508 ns | 66,170 ns | 1.3x faster | 12 | 944 | 47,312 |
| glyphs: the advance of one | 9 ns | 11 ns | 1.3x faster | 1 | 0 | 0 |
| find a resource of the window from an element | 43 ns | 62 ns | 1.4x faster | 0 | 0 | 0 |
| detach: Border | 460 ns | 664 ns | 1.4x faster | 0 | 17 | 826 |
| recycle: a page of a list | 14,595 ns | 21,143 ns | 1.4x faster | 2.3 | 284 | 20,351 |
| style: added to the window | 441 ns | 630 ns | 1.4x faster | 0 | 0 | 569 |
| attach: Border | 705 ns | 1,081 ns | 1.5x faster | 0 | 9 | 2,916 |
| detach: TextBox | 34,043 ns | 49,767 ns | 1.5x faster | 0 | 18 | 18,018 |
| value: by a brush | 988 ns | 1,487 ns | 1.5x faster | 0 | 8 | 3,297 |
| glyphs: that of a character | 21 ns | 33 ns | 1.5x faster | 1 | 0 | 0 |
| make an element with five values | 216 ns | 346 ns | 1.6x faster | 1 | 120 | 2,256 |
| attach an element, and take it away | 1,018 ns | 1,660 ns | 1.6x faster | 1 | 120 | 3,915 |
| attach an element a style gives a brush, and take it away | 1,325 ns | 2,060 ns | 1.6x faster | 1 | 120 | 4,163 |
| select an item of a list | 308 ns | 487 ns | 1.6x faster | 2 | 0 | 1,504 |
| focus: the next text box | 20,286 ns | 32,070 ns | 1.6x faster | 1 | 0 | 54,264 |
| enable: a panel of 1000 | 4,940 ns | 8,020 ns | 1.6x faster | 0 | 0 | 2,600 |
| text: a line that is formatted | 3,129 ns | 4,964 ns | 1.6x faster | 4 | 56 | 2,704 |
| text: a line that is laid out | 2,702 ns | 4,347 ns | 1.6x faster | 3 | 1,880 | 1,752 |
| set the same value | 4 ns | 8 ns | 1.7x faster | 0 | 0 | 0 |
| attach an element a style gives two values, and take it away | 1,200 ns | 2,072 ns | 1.7x faster | 1 | 120 | 4,411 |
| value: by two numbers | 941 ns | 1,574 ns | 1.7x faster | 0 | 8 | 3,465 |
| walk: down a window again | 28 ns | 47 ns | 1.7x faster | 0 | 0 | 126 |
| read the bounds | 1 ns | 2 ns | 1.8x faster | 0 | 0 | 0 |
| detach: Slider | 18,920 ns | 34,451 ns | 1.8x faster | 0 | 18 | 13,987 |
| detach: a page of 1,000 | 6,644 ns | 11,630 ns | 1.8x faster | 0 | 16 | 4,191 |
| value: by a dynamic resource | 1,051 ns | 1,898 ns | 1.8x faster | 0 | 8 | 3,857 |
| use: a character typed into a text of the model | 33,421 ns | 59,077 ns | 1.8x faster | 5.2 | 147 | 16,191 |
| text: a line that is too long and ends with an ellipsis | 3,167 ns | 5,828 ns | 1.8x faster | 3 | 2,032 | 3,944 |
| read a value that is inherited | 3 ns | 5 ns | 1.9x faster | 0 | 0 | 0 |
| detach: Button | 3,442 ns | 6,660 ns | 1.9x faster | 0 | 18 | 4,282 |
| bring an item of a list into view | 115,625 ns | 232,026 ns | 2.0x faster | 18 | 1,944 | 159,076 |
| disable: a panel of 1000 | 4,541 ns | 9,303 ns | 2.0x faster | 0 | 0 | 3,460 |
| walk: the window of an element | 17 ns | 34 ns | 2.0x faster | 1 | 0 | 0 |
| use: a list turned by the wheel | 62,737 ns | 124,991 ns | 2.0x faster | 7.6 | 345 | 49,859 |
| read a value that is not set | 2 ns | 5 ns | 2.1x faster | 0 | 0 | 0 |
| inherit a value | 16 ns | 34 ns | 2.1x faster | 0 | 0 | 0 |
| use: another tab | 17,905 ns | 37,029 ns | 2.1x faster | 13 | 440 | 32,304 |
| detach: ComboBox | 19,773 ns | 43,010 ns | 2.2x faster | 0 | 18 | 15,491 |
| set a value a listener hears | 19 ns | 45 ns | 2.3x faster | 0 | 80 | 80 |
| attach: Button | 10,116 ns | 22,769 ns | 2.3x faster | 0 | 10 | 40,618 |
| attach: Slider | 107,146 ns | 241,458 ns | 2.3x faster | 0 | 10 | 189,052 |
| pointer: over a button | 16,597 ns | 38,026 ns | 2.3x faster | 1 | 0 | 9,339 |
| use: a drop-down opened and closed | 49,387 ns | 111,685 ns | 2.3x faster | 5 | 0 | 130,626 |
| text: a character of a page that wraps | 145 ns | 341 ns | 2.3x faster | 0 | 4 | 27 |
| text: a text block that gets another one, and is laid out | 2,430 ns | 5,586 ns | 2.3x faster | 1 | 0 | 3,457 |
| a class that turns three values on or off | 90 ns | 214 ns | 2.4x faster | 1 | 0 | 242 |
| a binding to a text, updated | 73 ns | 176 ns | 2.4x faster | 1 | 56 | 176 |
| use: a slider of the model moved | 13,669 ns | 33,250 ns | 2.4x faster | 4 | 248 | 8,339 |
| local: a value over a style | 20 ns | 49 ns | 2.5x faster | 1 | 0 | 80 |
| class: removed | 79 ns | 206 ns | 2.6x faster | 1 | 0 | 240 |
| a binding to a number, updated | 53 ns | 144 ns | 2.7x faster | 0 | 80 | 200 |
| attach: ComboBox | 106,670 ns | 298,598 ns | 2.8x faster | 0 | 10 | 216,821 |
| class: added | 88 ns | 251 ns | 2.9x faster | 1 | 0 | 504 |
| use: a frame of an application | 450,483 ns | 1,398,497 ns | 3.1x faster | 51.9 | 12,522 | 625,359 |
| set a brush | 37 ns | 116 ns | 3.2x faster | 1 | 0 | 80 |
| attach: TextBox | 124,055 ns | 399,415 ns | 3.2x faster | 0 | 10 | 255,259 |
| detach: CheckBox | 6,273 ns | 20,429 ns | 3.3x faster | 0 | 18 | 7,995 |
| use: a button with a handler pressed | 130,259 ns | 443,045 ns | 3.4x faster | 3 | 96 | 123,560 |
| set a value nobody hears | 11 ns | 43 ns | 4.0x faster | 0 | 0 | 80 |
| attach: a page of 1,000 | 22,395 ns | 88,630 ns | 4.0x faster | 0 | 8 | 51,501 |
| select: the next item | 4,197 ns | 16,805 ns | 4.0x faster | 8 | 80 | 10,232 |
| attach: TextBlock | 1,121 ns | 4,809 ns | 4.3x faster | 0 | 10 | 5,652 |
| attach: CheckBox | 34,209 ns | 153,320 ns | 4.5x faster | 0 | 10 | 120,180 |
| set an enumeration | 10 ns | 48 ns | 4.9x faster | 0 | 0 | 64 |
| variant: light to dark, 10,000 | 3,118 ns | 15,259 ns | 4.9x faster | 0 | 0 | 3,398 |
| draw: a formatted text | 748 ns | 3,703 ns | 4.9x faster | 0 | 0 | 2,205 |
| variant: light to dark, 1,000 | 1,730 ns | 9,426 ns | 5.4x faster | 0 | 0 | 3,164 |
| pointer: press and release a button | 137,593 ns | 826,465 ns | 6.0x faster | 2 | 0 | 125,206 |
| a window of 100,000 elements appears | 2,881 ns | 17,970 ns | 6.2x faster | 2 | 269 | 8,548 |

## Goals and where they stand

Every goal that was set for this work, with what was measured last (24 December 2026 on an Apple M3 Pro, where no other date or machine is named). "Open" is a
goal that is not reached; none was dropped because of its number.

| Area | Goal | Measured | State |
|---|---|---|---|
| Frames | No scene needs more work than on `main`, all threads counted on a real GPU | 1.23 to 23.6 times fewer instructions for a picture in all 15 scenes (Apple M3 Pro, Metal). By thread, the render thread alone has more in `cards` (96.0 against 45.3 million), as it draws without the band threads there, and slightly more in `moves` (61.2 against 58.1) and `gauntlet` (60.5 against 59.5) | Reached for all threads together, not for the render thread alone in three scenes |
| Frames | A frame draws what changed and no more | `moves` draws the 500 of 4,000 tiles that change (3,876 before), `items` 329 of 6,000 elements (5,792 before), `rows` 46,105 of 4.2 million pixels | Reached |
| Frames | No frame of any scene slower than on `main`, the worst one included | Apple M1, Metal: 99 of 100 frames of the gauntlet are within 33.1 ms (`main` 46.0), of the patchwork within 36.4 (49.1), with band threads within 21.2 (24.1). The single slowest frame of the patchwork with band threads takes 32.6 ms (27.0). In the other scenes the average was measured: 17 of 19 are faster, `transforms` takes 8.44 ms instead of 8.30, and `paragraph` 3.76 instead of 3.34, as macOS puts it on the small cores | Reached for 99 of 100 frames of gauntlet, patchwork and walls. Open for the slowest one of the patchwork |
| Frames | No GPU time above `main` | Apple M1: gauntlet 10.5 against 12.7 ms, patchwork 5.8 against 8.9, `rows` 6.4 times less, the others the same or less; `list` 2.15 against 1.83 ms (0.85x) | Open for simple lists |
| Frames | 60 frames a second in the application of the comparison, the same program on both sets of packages (22 December) | 57.0, 50.6 and 53.2 frames a second in its three screens; official packages 9.7, 12.1 and 5.4 (4.2x to 9.9x) | Nearly reached |
| Start | The first window of a .NET application no later than with the official packages | 59.6 against 344.1 ms (5.77x); from the start of the program to the end of a second window 118.0 against 449.1 ms (3.81x). Until the program begins: 23.3 against 21.5 ms (0.92x) | Reached |
| Start | The first window of a theme twice as fast as with the engine of the original | Fluent 19.4 against 18.7 million instructions (0.96x), Simple 11.5 against 11.2 (0.98x), WinUI 25.1 against 23.8 (0.95x) | Open: themes built ahead of time |
| Styles | What happens all the time (pointer, press, focus, selection) at least 1.5x faster than with the engine of the original | Pointer over a button 1.5x, over an item 1.6x, select the next item 2.7x, 1,000 items 3.2x; focus 1.2x, press 1.2x, release the same | Partly reached |
| Styles | The number of rules costs nothing | 100 rules of one type 66.3x faster than the original; 10,000 rules cost what 100 do, about 0.17 µs for an element | Reached |
| Styles | To give an element its styles in less than 100 ns, to take them away in less than 50 ns | 152 to 174 ns and 74 ns | Open |
| Styles | No case slower than with the engine of the original | Of 189 cases 128 are faster, 36 the same, 25 slower: 0.57x to 0.95x, among them a value by a binding (0.77x) or by a template (0.78x), an element without a rule (0.61x), a text box that is taken away (0.74x) | Open |
| Calls of .NET | No operation slower than with the official packages | Of 118 operations 87 are faster, 3 the same, 28 slower. Slower are small reads of the tree (1 against 4 ns), bitmaps and brushes that are made (0.31x to 0.37x), timers (0.3x to 0.6x), a transition that starts (0.44x) | Open |
| Calls of .NET | An element is made no slower than with the official packages | 94 against 56 ns (0.59x), least of three turns; on average 188 against 133 ns (0.71x). It takes 120 instead of 1,080 bytes of .NET | Open |
| Calls of .NET | A change of a property reaches those who hear it at half the cost | A value nobody hears 11 against 43 ns (4.0x), one that is heard 19 against 45 ns (2.3x), a brush 37 against 116 ns (3.2x), a class that turns three values 90 against 214 ns (2.4x) | Reached against the official packages; not measured apart from the rest |
| Calls of .NET | Bindings no slower than with the official packages | A number 53 against 144 ns (2.7x), a text 73 against 176 ns (2.4x); before this work a text took 627 ns | Reached |
| Calls of .NET | Selection no slower than with the official packages | Select the next item 4.2 against 16.8 µs (4.0x), an item of a list 308 against 487 ns (1.6x); before this work 2,456 ns | Reached |
| Values by key | A change of the theme variant and of what is looked up by key at least 2x faster | 1,000 elements 1.73 against 9.43 µs (5.4x), 10,000 elements 3.12 against 15.3 µs (4.9x); a value by key in a style 1.8x; the scene `theme_switch` 1.28x against `main` | Reached against the official packages |
| Transitions | A running transition is a row of one table for each clock, at least 3x fewer instructions for a change | The first step is done: the values of an animation are read by .NET without a call. A transition that starts takes 692 against 303 ns (0.44x) | Open |
| TreeDataGrid | Its first display no slower than with the official packages (20 December, not measured again) | 10.48 against 8.80 million instructions (0.84x), from 11.65 | Open |
| TreeDataGrid | Its scrolling no slower than with the official packages (20 December, not measured again) | 16 of 22 benchmarks faster, up to 7.7x; scrolling by whole columns 8 to 11% slower | Partly reached |
| C ABI | Each new way over the boundary at least 3x faster in its case, or it is left out | Lists of rows 1.06x to 1.7x, reads of values in memory and half the bytes for an element below 3x: all three left out. Events as records: not decided | Decided for three of four |
| Memory | No scene needs more memory than on `main` | Apple M1, after the frames: gauntlet 169 against 226 MB, patchwork 383 against 541, still wall 1,208 against 1,733; the start of 58,696 tiles 1,191 against 1,709 MB. No scene is above `main` | Reached |
| Size | The whole library for macOS arm64 below 25 MB, stripped | 33.3 MB with optimization across all crates, 36.2 MB before it | Open |
| Size | A complete trimmed application about 22.5 MB, .NET included | Not reached: the official packages make 24.5 MB, and 34.7 MB with native libraries for two processors | Open |
| Size | FerroUI in a .NET application no more than 1.25x of a hello world in Rust | Not measured on this state | Open |
| Code | Handwritten C# about 4,000 lines | 7,965, from 43,983 | Open |
| Code | Linked official C# below 45,000 lines, each file with its reason | 19,493 lines in 311 files, from 109,854; none without a reason | Reached |
| Style engine as proven | The same values and the same notifications as the engine of the original | 0 of 3,000 random histories differ in a value; 4 of 3,000 differ in the order of notifications, 16 of 3,000 where looked-up values are shared, 0 of 1,200 with lists of templates | Values reached, order open |

### Where this branch is worse than main

`scripts/perf/gate.py` with the suites `gauntlet` and `frames`, on an Apple M1 with Metal, `main` at `23c0c29a3d` against `56c03adb34`, 24 December 2026. The gate compares 1,123 numbers. 736 are better than on `main`, 24 are worse by more than their tolerance, and 4 could not be told on this machine, so **the gate does not pass**. No scene takes more memory than on `main`, and no start is slower. The 24 lines have eight causes:

| Where | main | This branch | Cause | State |
|---|---:|---:|---|---|
| `list` on the GPU | 1.83 ms | 2.15 ms | Scrolled pixels are copied in two passes, which costs the GPU more than drawing these simple cards. The whole frame is faster nevertheless (3.54 to 3.17 ms) | Open: a copy in one pass |
| Patchwork with three band threads, its single slowest frame | 27.0 ms | 32.6 ms | A frame that draws all comes after many small ones, and the work is not yet spread well over the threads. 99 of 100 frames are within 21.2 ms (main 24.1) | Open |
| Patchwork: 7 to 12% of the frames count as spikes, later frames take longer than early ones | 0 | 17 to 28 of 240 frames | A frame counts as a spike when it takes much longer than the middle one. The middle one went from 34.8 to 13.2 ms and from 15.1 to 3.6 ms; 99 of 100 frames are shorter than on `main` | Follows from the gain |
| Patchwork: memory that is added during the frames | 2.9 to 22.4 MB | 8.5 to 37.2 MB | It begins lower and ends 158 to 171 MB below `main` (383 against 541 MB, 432 against 603 MB) | The total is lower |
| Gauntlet with three band threads, the render thread alone | 56.1 M | 59.8 M | Joining short texts is done there and saves more in the band threads. All threads together: 1.18x fewer | By design |
| `rows`, `cards` and patchwork: command buffers for a frame | 2.0 to 2.6 | 2.2 to 3.0 | The copy of scrolled pixels, or a frame that goes from band threads to direct drawing, has its own | By design |
| `transforms` and `pile` without a GPU, own code only, and small counts of system threads in `list`, `transforms` and of the render thread in `paragraph` | | +4,600 to +69,000 instructions | The changed places of a frame are found before it is drawn. On Metal the same frames take 1.27 to 2.45 times fewer instructions in total | By design |
| `paragraph` and `recolor`, times | 3.34 and 0.49 ms | 3.76 and 0.64 ms | macOS gives the lighter program the small cores of the M1 (15% of its instructions run on the big ones, 91% of `main`'s). With both on the small cores a frame of `paragraph` takes 5.6 against 8.6 ms, with 1.48 times fewer instructions | Of the system, checked in three turns |

## What limits whole applications

The same application, compiled for both sets of packages, on 22 December 2026 (Apple M3 Pro, a display of 60 Hz,
the second start, the mean of two rounds of 14 seconds; the first start in brackets):

| Scene | Frames a second | Official packages | Factor | First frame | Official packages | Factor |
|---|---:|---:|---|---:|---:|---|
| Many animated elements | 57.0 (49.8) | 9.7 (8.5) | 5.9x faster | 0.51 s (1.74 s) | 0.93 s (3.03 s) | 1.8x faster |
| A wall of 352,000 elements | 50.6 (45.2) | 12.1 (10.2) | 4.2x faster | 2.21 s (3.45 s) | 8.55 s (9.84 s) | 3.9x faster |
| A page of pictures, text and a chat | 53.2 (47.3) | 5.4 (4.5) | 9.9x faster | 0.80 s (2.09 s) | 2.40 s (4.13 s) | 3.0x faster |

A frame takes 44, 14 and 61 ms of processor time over all threads, with the official packages 179, 112 and 265 ms.
The two rounds differ by 2% in frames and 5% in the first frame. All rows of a grid have their own heights here.
(A table that stood here before had been measured with an older build, in which the rows were equal.)

**The start against the official packages**, the same program with a page of common controls and no screen
(`benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> start`), a process of its own for each turn, the middle of ten turns
in milliseconds:

| Until | Official | Ours | Factor | Official, compiled ahead | Ours, compiled ahead | Factor |
| --- | --- | --- | --- | --- | --- | --- |
| the program begins | 21.5 | 23.3 | 0.92x | 21.1 | 25.0 | 0.84x |
| the application is set up, from there | 71.6 | 31.9 | 2.24x | 20.8 | 27.2 | 0.76x |
| the first window is shown and closed, from there | 344.1 | 59.6 | 5.77x | 119.9 | 35.5 | 3.38x |
| a second window is shown and closed, from there | 11.2 | 3.1 | 3.61x | 7.5 | 3.6 | 2.08x |
| all of it | 449.1 | 118.0 | 3.81x | 168.1 | 91.2 | 1.84x |

The first three columns are of 24 December, those compiled ahead of 22 December.

*Compiled ahead* is what an application gets with `PublishReadyToRun`: the assemblies have machine code beside their own,
which `ahead.sh` makes for the measurement, of all assemblies of both programs. Compiling them together gives no more than
each for itself. The time before the program begins is slower than with the official packages: it is the host of .NET, which
looks at each assembly beside the program. This one has 36, as it refers to every package, and the other one 19. Compiled ahead, the
setting up was slower too on 22 December.

**The start against the same application in Rust**, from the start of the program to the first frame, without the
tools of the comparison, the median of several second starts:

| Scene | FerroUI.DotNet | FerroUI in Rust | Factor |
|---|---:|---:|---|
| Many animated elements | 0.29 s | 0.24 s | 0.8x |
| A wall of 352,000 elements | 1.09 s | 0.78 s | 0.7x |
| A page of pictures, text and a chat | 0.47 s | 0.36 s | 0.8x |

Styles, layout and drawing take the same time in both. What .NET adds is the making of the elements: a second
object for each, and the memory it takes from the collector. When this was measured .NET also kept the trees a
second time. It does not any more ([the trees are FerroUI's](dotnet-architecture.md#36-the-trees-are-ferrouis)),
and these times have not been taken again since. On the page the thread that draws sets the frame rate, in .NET as
in Rust.

From the measurements of [performance-map.md](performance-map.md), taken before the present packages:

- **A large window in .NET** (100,000 elements, without drawing) appears in 335 ms, with the official
  packages in 1,784 ms: 5.3x faster, with 979 bytes of .NET for an element instead of 10,740. The older
  numbers of the map, 3.3 s for 352,176 elements with 1.3 s for the collector, are from before that. The
  collector still takes a part of it, see below.
- **The first window of a theme**: 0.92 to 0.94x of the original's style engine. Making its rules takes
  about 15%.
- **A page of pictures, text and a chat**: the thread that draws set the time, 30 ms a frame in .NET
  and 23 in Rust. With the present packages the page runs at 53 of 60 frames a second, as above.

## Order of work

1. **What takes as long as before**: a brush, a text by a binding, a class that turns values on or off, a window
   that is shown and closed. Each of them makes one call or tells a change that nobody hears.
2. **Making an element**: the object of .NET, its weak handle and its record. Fewer fields are the way
   ([the thin object](dotnet-architecture.md#35-the-thin-object)). In FerroUI the objects themselves cost little now; what is
   left is the way of an element with a template through a tree, above all of one with many parts: a text box is laid out for the
   first time in 235 microseconds and leaves the tree in 68 (`cargo bench -p ferroui-capi --bench making`).
3. **Calls of the input**: a pointer over a button makes 9 calls and a click 16, most of them for values
   FerroUI has beside the event already.
4. **Drawing**: runs of glyphs kept for the renderer instead of being replayed.

## Measured and left as it is

**The settings of the collector.** What they do for the large window, and to a program that holds 100,000
objects and goes on allocating for 12 seconds:

| Setting | The window appears | Factor | Steps longer than a frame of 16 ms | The longest |
|---|---:|---|---:|---:|
| As .NET sets it | 335 ms | 1x | 4 | 18 ms |
| No collector beside the program | 226 ms | 1.5x faster | 282 | 61 ms |
| A young generation of 64 MB | 307 ms | 1.1x faster | 275 | 43 ms |
| No collector beside the program while the window is built only | as .NET sets it | 1x | | |

The second and the third make a running program stop visibly, and the last one brings nothing: having the collector
beside the program costs, not that it runs. An application that builds large windows and shows no motion
can choose `ConcurrentGarbageCollection` for itself; the packages do not.

What the packages do instead (`FerroStart.cs`): the collector waits until the first window has drawn its second
frame, for at most 220 MB and 5 seconds. A program that opens a window makes objects then and drops nearly none.
A window without a screen, as in tests, does not wait.

## Done

| Step | Operation | Before | After | Factor |
|---|---|---:|---:|---|
| The collector waits for the second frame of the first window | the first frame of the wall of 352,000 elements, started again | 1.44 s | 1.17 s | 1.2x faster; one step of about 48 ms after it instead of 33 |
| The same | the first frame of the page of pictures, text and a chat, started again | 0.52 s | 0.47 s | 1.1x faster |
| The selection is not read again after each selection: 5 calls instead of 14, 552 bytes instead of 1,000 | select an item of a list | 2,456 ns | 2,043 ns | 1.2x faster (0.22x of the official packages) |
| A change of the selection carries its ranges, and makes lists of them when a handler asks: in FerroUI alone 7,742 instructions instead of 14,937 and 2 blocks of memory instead of 15 | select an item of a list | 2,043 ns | 1,795 ns | 1.1x faster (0.25x of the official packages) |
| A string for a text goes to FerroUI once, with its characters: one call instead of two, no call back, 96 bytes instead of 176 | a binding to a text, updated | 627 ns | 520 ns | 1.2x faster (0.32x of the official packages) |
| That text is moved into the property once, not copied and compared before | a binding to a text, updated | 520 ns | 351 ns | 1.5x faster |
| It is asked for each element whether FerroUI changes its text itself: one text box in a program had taken the short way from every text block | a binding to a text, updated, where the other controls are used too | 641 ns | 395 ns | 1.6x faster (0.42x of the official packages) |
| A property is heard by two exact marks, so that the listener of the data context does not make `Width` heard, and what a binding gives has its slot in the object: .NET writes it there | a binding to a number, updated | 234 ns | 65 to 92 ns | 2.6 to 3.6x faster (1.3 to 1.9x of the official packages) |
| All that inherit from the same object read a value together, until one of two versions changes | read a value that is inherited | 19 ns | 5.8 ns | 3.3x faster (the same as the official packages) |
| A text goes past the expression of its binding to both properties with one call | a binding to a text, updated | 370 ns | 253 ns | 1.5x faster (0.66x of the official packages) |
| What tells one subscriber of a weak event makes no list of them and takes no lock, and a getter of a source is looked up once for its class, not at each change | a binding to a text, updated | 242 ns, with earlier steps | 129 ns | 1.9x faster (1.2x of the official packages) |
| The same | a binding to a number, updated | 65 to 92 ns | 45 ns | 1.4 to 2.0x faster (2.3x of the official packages) |
| A path is read once for all bindings with its text | a value by a binding in a style | 2,401 ns | 1,765 ns | 1.4x faster (the same as the official packages) |
| An inherited object, as a font family, is given to FerroUI where it is set, not again to every element below, which inherits it there as well | the first frame of the wall of 352,000 elements, started again | 1.97 s | 1.69 s | 1.2x faster |
| The same | the first frame of the page of pictures, text and a chat, started again | 0.57 s | 0.51 s | 1.1x faster |
| An element holds its one child itself, and a panel the list the application filled; a list of its own is made when somebody asks for one | the first frame of the wall, started again | 1.69 s | 1.44 s | 1.2x faster |
| The same | the first frame of the page, started again | 0.51 s | 0.45 s | 1.1x faster |
| A class of .NET says which inherited changes it hears, so FerroUI asks once instead of telling every element below | the first frame of the wall of 352,000 elements, started again | 1.17 s | 1.09 s | 1.1x faster |
| A value is cleared without being read before, where an object has nothing but values of its own | clear a local value | 2 calls | 1 call | half the calls |
| Only .NET hears a value: .NET writes it in the object and tells the change itself, and FerroUI is not asked | set a value a listener hears | 59 ns | 18 ns | 3.3x faster (2.0x of the official packages, before 0.61x) |
| An enumeration whose members are numbered from 0 is written by .NET as its number, which is checked against how many there are | set an enumeration | 37 ns | 8 ns | 4.6x faster (4.5x of the official packages, before 0.94x) |
| An object that is the only copy of a value is replaced where it lies | set a brush | 120 ns | 99 ns | 1.2x faster (0.85x of the official packages) |
| The bindings are those of the original, which write to the slots; who hears one property is asked for that one alone, with arguments that are used again: a binding to a text takes 1 call and 96 bytes, one to a number none and 120 | a value by a binding in a style | 2,650 ns | 2,401 ns | 1.1x faster (0.7x of the official packages, before 0.65x) |
| The same: about 1,900 handwritten lines of C# and 760 of Rust less. The expression runs in .NET, where its objects are, and FerroUI has the value | a binding to a text, updated | 253 ns | 242 ns | the same (0.61x of the official packages) |
| A change of the selection says which item is the selected one, its event is raised along the way FerroUI has built already, and no arguments are made for an event that nobody hears | select an item of a list | 1,965 ns | 1,508 ns | 1.3x faster (0.24x of the official packages) |
| What a change of a property has an effect on is known for each class, and done at once where nobody else hears the change ([how](style-engine.md#5-going-from-state-to-state)) | a class that turns three values on or off | 242 ns | 206 ns | 1.17x faster |
| The same | a local value over a style | 54 ns | 40 ns | 1.35x faster |
| The same, and a class is found by its text without making one | class: added | 234 ns | 210 ns | 1.11x faster |
| The same | class: removed | 250 ns | 228 ns | 1.10x faster |
| A cleared local value returns to the value of the style without a look at the element | local: cleared | 107 ns | 40 ns | 2.7x faster |
| The trees are FerroUI's alone (below, "One tree"; counted, not timed) | an element added to a panel, and taken away with the others | 3 calls, 304 bytes | 1 call, 120 bytes | 3x fewer calls, 2.5x fewer bytes |
| The same | make an element | 216 bytes | 144 bytes | 1.5x fewer bytes |
| An object of FerroUI is written where it stays, not made on the stack and copied ([how](porting/desktop-performance.md)) | make a border in FerroUI, without .NET | 58 ns | 25 ns | 2.3x faster |
| The same | make a button in FerroUI, without .NET | 82 ns | 57 ns | 1.4x faster |
| The values an element has from its template are one block, and what the class or the theme gives is shared | the values, styles and resources of a button | 8,350 bytes in 68 blocks | 4,877 bytes in 53 blocks | 1.7x fewer bytes |
| The same | those of a row of a table | 44,927 bytes in 389 blocks | 16,816 bytes in 183 blocks | 2.7x fewer bytes |

The lines on a first frame are times from the start of the program to its first frame, the median of five starts, without the
tools of the comparison above; they do not replace the figures of that table.

**A fault that had made one screen look faster.** The height of a row of a grid was a value that no way took to
FerroUI, so every row had the same share: `56,Auto,2*,*` came out as four equal rows. Columns were right. Now
lengths, weights of fonts, points with a unit and states that can be none are one value on both sides, without a
text between them, and own test 56 holds it. The screen of many animated elements shows a list twice as high as
before, and its first frame takes 0.26 s instead of 0.23 s; the page draws its real rows too, in 0.50 s instead of 0.45 s. The table of whole applications above has them.

**One tree.** .NET had kept the children, the parents and the roots of every element a second time, and heard of
each element that came or went. Now it asks FerroUI, has a list of children only where somebody asks for one, and is
called only where a class overrides the member for it or somebody listens. Counted on 22 December: an element that is
added to a panel and taken away with the others is one call and 120 bytes instead of three calls and 304 bytes, and a
border takes 144 bytes in .NET instead of 216. What the start and the memory of whole applications gain by it is not
measured yet.

**Fewer bytes for an element.** A border takes 260 bytes in .NET instead of 292, one with a child 512 instead of
728: a list of who inherits from an element was written and never read, the arguments of a change were made for a
child that only its class looks at, and what few elements have has one field. The first frame of the wall does not
change with it (1.41 s before and after), so the amount of what is allocated is not what limits it.

**Elements without a finalizer.** An element had a small object with a finalizer that gave its handle back. Now one
look after a collection goes through the weak handles of all elements, the young ones after each collection and the
others after a full one, and gives back those whose object is gone. A border takes 208 bytes in .NET instead of 260.
That a dropped tree is waiting is told to the collector in steps of an eighth of the elements in use, not in small
ones, which had kept its thread busy for 15% of the time on the page. The start of the wall is the same (1.44 s
before, 1.43 s after).

**The ring has drawings only.** Commands for elements were a second way for what values in shared memory do already.
Without them there is one way for a value, and less code on both sides. No application is faster or slower for it.

**`Show()` runs no jobs.** Showing a window had run what the application had posted, inside the call. It runs later
now, as with the official packages. A window of the headless platform still runs them, since nothing else does there.

A text had been kept twice, as the object of .NET and as the text of FerroUI, with a call back to .NET
between the two. That was taken for half of the time of an update; without it an update took a sixth
less.

Each step is measured with `compare` before and after; one that makes another operation slower does not
go in. The handwritten C# goes in the same order, as its hottest parts are the calls named above.

## Memory that grew with the frames

A window whose drawings change makes, in every frame, recordings that live until the next one, and between them some
that stay as long as the window. While all of them were cut from shared pieces of memory, 64 KiB each, a piece was free
again when the last recording in it was gone: one that stayed kept the room of the hundreds that had been beside it.
The memory followed the recordings there had been, not those there were.

A finished recording has a block of its own length now (`rendering/composition/drawing/recording_block.rs`):

- It is written over the recording it replaces, where that is as long, on the UI thread and on the render thread. A tile
  that takes another colour asks nobody for memory.
- Otherwise its block goes to the thread that drops it, which keeps 64 KiB of such blocks for its next recordings and
  gives the rest to the allocator. There is nothing to clean up after a burst.
- A recording of more than 4 KiB stays in the buffer it was made in.

The memory of the process after 310 frames, and how much of it came in the last 240, in megabytes: the middle of three
runs of each version, taken in turns on an Apple M3 Pro. "A buffer each" is the main branch, where a finished recording
keeps the buffer it grew in:

| Scene | A buffer each | Shared pieces | A block each | Against the shared pieces |
|---|---:|---:|---:|---|
| Many animated elements, memory | 190.2 | 196.5 | 170.6 | 1.15x less |
| The same, growth | 4.4 | 9.2 | 3.4 | 2.7x less |
| A patchwork of patches that change, memory | 513.6 | 415.4 | 403.9 | 1.03x less |
| The same, growth | 24.6 | 34.5 | 25.0 | 1.4x less |

In one of the three turns the system took memory back from the first scene in two of the versions, which the middle
leaves out. The instructions of a frame are the same with the shared pieces and with the blocks, within what the runs of
one version differ by; only in the scene where 150 tiles take another colour in each frame the UI thread took 1% more,
10,000 instructions, which writing over the recording that is replaced is there to save.

That a recording has its bytes until it is dropped, that a thread keeps no more than its limit and that recordings that
stay do not keep the room of the others are tests beside the code. That a block belongs to one recording at a time,
whatever threads make and drop them, and that the memory is at most that of the recordings and the limit of each thread
is proved in `formal/FerroLean/Src/FerroUIBase/RecordingBlocks.lean`.
