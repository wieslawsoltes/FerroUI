# Performance review

Where time goes from a call of .NET through the C ABI into the engine, layout and drawing, what is
slower than it should be, and the order in which it is changed. The comparison was measured on
26 December 2026 on an Apple M3 Pro, FerroUI.DotNet against the official packages 12.2.2. All goals and
what was measured for them are under [Goals](#goals-and-where-they-stand), the steps that led here under
[Done](#done), each with its own figures.

How to repeat it: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> compare`
runs the same program on both sets of packages in turns and adds the calls and the memory of each
operation. A factor says how many times as fast something is: 2x takes half the time, 0.5x twice the
time. What limits whole applications is in [performance-map.md](performance-map.md), the style
engine alone in [style-engine.md](style-engine.md), how the two sides share their state in
[dotnet-architecture.md](dotnet-architecture.md).

## Result

Of 135 operations 111 are faster than with the official packages, 3 the same, 21 slower, and the middle one is 1.66x faster (26 December 2026). On 24 December it was
87, 2 and 29 of 118; the list has grown by operations that were not measured before, and eleven of the slower ones are among those. On 21 December, before this review, 25 of 62 were slower, the
worst of them five times: selecting an item of a list took 2,456 ns instead of 453, a text by a binding 627 instead of 168.

- **What an application does** (a character typed, a button pressed, a list turned by the wheel, another tab) is 1.2x to 25x faster, to show elements and take them away 1.3x to 4.7x.
- **A data context that changes** is the slowest: 0.15x to 0.35x for each element that hears it. .NET is told element by element, where the official packages walk over objects that are all theirs.
- **A value that is set and taken away again** takes 0.42x to 0.73x of the speed, as the second half is a question to FerroUI for the value below. Set alone it is 1.6x to 4.9x faster.
- **Making an element** has not reached the official packages: 0.52x to 0.60x by the least time, for 128 instead of 1,080 bytes. .NET has an object, a weak handle and an entry in a table for each,
  and FerroUI has the element. Counted with the work of the collector it is 2,406 against 4,758 instructions.
- **The first way down a new page** makes the .NET objects of what FerroUI has built: 0.56x to 0.63x. A page that is made, shown and gone through is 1.6x faster all in all.
- **Small reads** of the tree took 4 ns instead of 1 on 24 December. They are level now to within 1 ns; the way up past all elements is 0.84x.

The table has the least time of three turns of both programs, the slowest factor first. Times are for one thing (an element, a value, an item) of a thousand; a page, a window and
a popup are one thing. The machine did other work beside it, which both programs met in turns. Four operations are left out: the frames of two running animations, of which the program saw none of ours,
and two that take less than the clock can tell on the official side (another color for all who paint with a brush, and a model that changes under a stronger value).

| Operation | Ours | Official | Factor | Bytes of .NET | Official |
|---|---:|---:|---|---:|---:|
| a text as another data context, for each who hears it | 432 ns | 66 ns | 0.15x, slower | 80 | 0 |
| walk: the pointer is over it | 1 ns | under 1 ns | 0.29x, slower | 0 | 0 |
| use a row again, for each of its cells | 455 ns | 139 ns | 0.3x, slower | 176 | 37 |
| another data context, for each who hears it | 191 ns | 67 ns | 0.35x, slower | 80 | 0 |
| set a text, and take it away | 308 ns | 131 ns | 0.42x, slower | 0 | 248 |
| read: what a scroll viewer shows | 1 ns | 1 ns | 0.5x, slower | 0 | 0 |
| make a control | 98 ns | 52 ns | 0.52x, slower | 128 | 888 |
| make an element | 100 ns | 56 ns | 0.56x, slower | 128 | 1,080 |
| walk: down a page for the first time, to the first of a type | 1,158 ns | 654 ns | 0.56x, slower | 376 | 776 |
| walk: down a page for the first time, for each control | 630 ns | 370 ns | 0.59x, slower | 691 | 508 |
| bitmap: one that is made and given back | 79 ns | 46 ns | 0.59x, slower | 88 | 168 |
| make a button | 104 ns | 62 ns | 0.6x, slower | 144 | 984 |
| set a brush as a current value | 176 ns | 107 ns | 0.61x, slower | 0 | 80 |
| walk: ten elements down a page for the first time | 1,369 ns | 864 ns | 0.63x, slower | 712 | 1,040 |
| set a brush, and take it away | 293 ns | 200 ns | 0.68x, slower | 0 | 248 |
| bind: a stronger value over a bound one, and away again | 313 ns | 227 ns | 0.73x, slower | 88 | 840 |
| walk: whether the window is above | 3 ns | 3 ns | 0.82x, slower | 0 | 0 |
| walk: up to the window, all above | 30 ns | 26 ns | 0.84x, slower | 56 | 56 |
| walk: the visual parent | 1 ns | 1 ns | 0.86x, slower | 0 | 0 |
| walk: the parent | 1 ns | 1 ns | 0.86x, slower | 0 | 0 |
| walk: effectively enabled | 1 ns | 1 ns | 0.86x, slower | 0 | 0 |
| walk: up to the window, by type in the logical tree | 15 ns | 15 ns | 1.0x, the same | 0 | 0 |
| walk: effectively visible | 1 ns | 1 ns | 1.0x, the same | 0 | 0 |
| read: whether a button is pressed | 1 ns | 1 ns | 1.0x, the same | 0 | 0 |
| lay out a panel of an application after one of a hundred changed | 94 ns | 105 ns | 1.1x faster | 0 | 123 |
| show a window and close it | 59,496 ns | 65,727 ns | 1.1x faster | 3,888 | 123,779 |
| walk: up to the window, by type | 18 ns | 21 ns | 1.1x faster | 0 | 0 |
| draw: a transform for one rectangle | 157 ns | 175 ns | 1.1x faster | 0 | 12 |
| lay out after all changed | 278 ns | 320 ns | 1.2x faster | 0 | 312 |
| style: removed from the window | 326 ns | 376 ns | 1.2x faster | 0 | 432 |
| local: cleared | 50 ns | 59 ns | 1.2x faster | 0 | 80 |
| walk: the children of an element | 6 ns | 7 ns | 1.2x faster | 56 | 56 |
| walk: what has two elements in it | 8 ns | 9 ns | 1.2x faster | 0 | 0 |
| use: an expander opened and closed | 6,847 ns | 8,475 ns | 1.2x faster | 96 | 5,480 |
| glyphs: the advance of one | 9 ns | 11 ns | 1.2x faster | 0 | 0 |
| brush: a new one | 67 ns | 81 ns | 1.2x faster | 72 | 616 |
| draw: a rectangle | 68 ns | 81 ns | 1.2x faster | 0 | 9 |
| animate: a transition that starts | 258 ns | 303 ns | 1.2x faster | 0 | 928 |
| read a value that is set | 4 ns | 5 ns | 1.3x faster | 0 | 0 |
| lay out after one of a hundred changed | 94 ns | 127 ns | 1.3x faster | 0 | 130 |
| await a job on the thread of the interface | 235 ns | 311 ns | 1.3x faster | 488 | 552 |
| detach: TextBlock | 656 ns | 850 ns | 1.3x faster | 18 | 827 |
| value: by a binding | 1,663 ns | 2,122 ns | 1.3x faster | 999 | 4,297 |
| value: by a template | 2,746 ns | 3,525 ns | 1.3x faster | 232 | 7,858 |
| use: a choice of the model turned | 4,424 ns | 5,726 ns | 1.3x faster | 136 | 4,560 |
| use: an item added to a list and removed | 48,143 ns | 64,880 ns | 1.3x faster | 944 | 47,313 |
| draw: a line | 62 ns | 80 ns | 1.3x faster | 0 | 5 |
| a brush that is a resource, replaced | 142 ns | 201 ns | 1.4x faster | 0 | 120 |
| post jobs to the thread of the interface, and run them | 89 ns | 126 ns | 1.4x faster | 168 | 200 |
| walk: down a page for the first time, by type, for each control | 67 ns | 91 ns | 1.4x faster | 0 | 0 |
| walk: down a window, by type | 7 ns | 9 ns | 1.4x faster | 0 | 0 |
| a brush from the variant, at another one | 232 ns | 343 ns | 1.5x faster | 0 | 122 |
| post jobs of two priorities in turns, and run them | 86 ns | 126 ns | 1.5x faster | 168 | 200 |
| style: added to the window | 403 ns | 608 ns | 1.5x faster | 0 | 569 |
| walk: down a window again, in the logical tree | 27 ns | 39 ns | 1.5x faster | 0 | 154 |
| use: a press the window hears before and after the control | 4,594 ns | 7,070 ns | 1.5x faster | 256 | 5,540 |
| text: the character at a point | 45 ns | 68 ns | 1.5x faster | 0 | 0 |
| glyphs: that of a character | 21 ns | 33 ns | 1.5x faster | 0 | 0 |
| glyphs: a run of ten | 57 ns | 87 ns | 1.5x faster | 208 | 496 |
| make an element with five values | 203 ns | 325 ns | 1.6x faster | 128 | 2,256 |
| set a value a listener hears | 23 ns | 38 ns | 1.6x faster | 80 | 80 |
| attach an element a style gives a brush, and take it away | 1,160 ns | 1,879 ns | 1.6x faster | 120 | 4,163 |
| detach: Border | 388 ns | 640 ns | 1.6x faster | 17 | 826 |
| recycle: a page of a list | 13,105 ns | 20,520 ns | 1.6x faster | 284 | 20,375 |
| walk: a page is made, shown and gone through, for each control | 25,363 ns | 39,412 ns | 1.6x faster | 1,062 | 57,395 |
| text: a line that is formatted | 3,089 ns | 5,006 ns | 1.6x faster | 56 | 2,697 |
| text: a line that is laid out | 2,679 ns | 4,396 ns | 1.6x faster | 1,880 | 1,752 |
| text: the place of a character | 187 ns | 301 ns | 1.6x faster | 0 | 208 |
| read the bounds | 1 ns | 2 ns | 1.7x faster | 0 | 0 |
| attach: Border | 612 ns | 1,046 ns | 1.7x faster | 9 | 2,916 |
| value: by two numbers | 846 ns | 1,455 ns | 1.7x faster | 8 | 3,465 |
| value: by a brush | 855 ns | 1,491 ns | 1.7x faster | 8 | 3,297 |
| set the same value | 4 ns | 8 ns | 1.8x faster | 0 | 0 |
| set a value, and take it away | 51 ns | 90 ns | 1.8x faster | 0 | 248 |
| a state of the theme, where the application has set the value it gives | 838 ns | 1,539 ns | 1.8x faster | 0 | 1,600 |
| a class that turns three values on or off | 93 ns | 169 ns | 1.8x faster | 0 | 504 |
| attach an element, and take it away | 906 ns | 1,587 ns | 1.8x faster | 120 | 3,915 |
| select an item of a list | 276 ns | 487 ns | 1.8x faster | 0 | 1,504 |
| walk: down a window again | 26 ns | 47 ns | 1.8x faster | 0 | 126 |
| make the window of a program, show it and close it | 1,339,010 ns | 2,443,430 ns | 1.8x faster | 53,022 | 2,153,059 |
| text: a line that is too long and ends with an ellipsis | 3,123 ns | 5,761 ns | 1.8x faster | 2,032 | 3,944 |
| set a text | 39 ns | 74 ns | 1.9x faster | 0 | 80 |
| read a value that is inherited | 3 ns | 5 ns | 1.9x faster | 0 | 0 |
| attach an element a style gives two values, and take it away | 1,050 ns | 1,966 ns | 1.9x faster | 120 | 4,411 |
| detach: Button | 3,326 ns | 6,432 ns | 1.9x faster | 18 | 4,282 |
| make a text block | 88 ns | 164 ns | 1.9x faster | 168 | 1,808 |
| read a value that is not set | 2 ns | 5 ns | 2.0x faster | 0 | 0 |
| start a timer again, and stop it | 62 ns | 125 ns | 2.0x faster | 120 | 208 |
| bring an item of a list into view | 106,822 ns | 210,071 ns | 2.0x faster | 1,940 | 159,075 |
| detach: a page of 1,000 | 5,659 ns | 11,353 ns | 2.0x faster | 16 | 4,191 |
| find a resource of the window from an element | 30 ns | 63 ns | 2.1x faster | 0 | 0 |
| detach: TextBox | 22,939 ns | 48,841 ns | 2.1x faster | 18 | 18,018 |
| class: removed | 77 ns | 164 ns | 2.1x faster | 0 | 240 |
| value: by a dynamic resource | 903 ns | 1,886 ns | 2.1x faster | 8 | 3,857 |
| items that are controls leave in another order than they came | 1,576 ns | 3,323 ns | 2.1x faster | 17 | 3,794 |
| a binding to a text, updated | 76 ns | 166 ns | 2.2x faster | 56 | 176 |
| a timer ticks | 84 ns | 188 ns | 2.2x faster | 168 | 256 |
| detach: Slider | 16,795 ns | 37,658 ns | 2.2x faster | 18 | 13,987 |
| detach: ComboBox | 18,489 ns | 40,799 ns | 2.2x faster | 18 | 15,491 |
| enable: a panel of 1000 | 3,498 ns | 7,821 ns | 2.2x faster | 0 | 2,600 |
| use: a list turned by the wheel | 57,308 ns | 125,701 ns | 2.2x faster | 325 | 49,881 |
| use: another tab | 16,636 ns | 37,002 ns | 2.2x faster | 360 | 32,304 |
| disable: a panel of 1000 | 3,811 ns | 8,910 ns | 2.3x faster | 0 | 3,460 |
| use: a character typed into a text of the model | 25,373 ns | 59,238 ns | 2.3x faster | 147 | 16,190 |
| text: a text block that gets another one, and is laid out | 2,441 ns | 5,646 ns | 2.3x faster | 0 | 3,457 |
| text: a character of a page that wraps | 143 ns | 343 ns | 2.4x faster | 4 | 27 |
| pointer: over a button | 14,873 ns | 36,947 ns | 2.5x faster | 0 | 9,337 |
| inherit a value | 12 ns | 31 ns | 2.6x faster | 0 | 0 |
| attach: Slider | 90,419 ns | 233,847 ns | 2.6x faster | 10 | 189,052 |
| use: a slider of the model moved | 12,829 ns | 32,842 ns | 2.6x faster | 248 | 8,338 |
| attach: Button | 8,350 ns | 22,855 ns | 2.7x faster | 10 | 40,618 |
| class: added | 91 ns | 247 ns | 2.7x faster | 0 | 504 |
| local: a value over a style | 14 ns | 41 ns | 2.8x faster | 0 | 80 |
| use: a drop-down opened and closed | 43,674 ns | 121,562 ns | 2.8x faster | 0 | 130,678 |
| walk: the window of an element | 12 ns | 33 ns | 2.9x faster | 0 | 0 |
| a binding to a number, updated | 50 ns | 150 ns | 3.0x faster | 80 | 200 |
| attach: ComboBox | 92,073 ns | 278,259 ns | 3.0x faster | 10 | 216,844 |
| set a brush | 37 ns | 116 ns | 3.1x faster | 0 | 80 |
| detach: CheckBox | 5,621 ns | 18,761 ns | 3.3x faster | 18 | 7,995 |
| set a value nobody hears | 10 ns | 36 ns | 3.6x faster | 0 | 80 |
| attach: TextBox | 106,801 ns | 393,834 ns | 3.7x faster | 10 | 255,376 |
| attach: CheckBox | 29,767 ns | 129,167 ns | 4.3x faster | 10 | 120,180 |
| attach: a page of 1,000 | 19,829 ns | 85,438 ns | 4.3x faster | 8 | 51,502 |
| attach: TextBlock | 1,020 ns | 4,817 ns | 4.7x faster | 10 | 5,652 |
| use: a frame of an application | 292,842 ns | 1,372,700 ns | 4.7x faster | 10,238 | 606,145 |
| set an enumeration | 9 ns | 46 ns | 4.9x faster | 0 | 64 |
| bitmap: its pixels, held and given back | 7 ns | 37 ns | 5.0x faster | 32 | 152 |
| draw: a formatted text | 745 ns | 3,742 ns | 5.0x faster | 0 | 2,205 |
| variant: light to dark, 10,000 | 2,740 ns | 14,678 ns | 5.4x faster | 0 | 3,398 |
| select: the next item | 2,858 ns | 16,986 ns | 5.9x faster | 0 | 10,232 |
| focus: the next text box | 4,875 ns | 30,690 ns | 6.3x faster | 0 | 54,264 |
| a window of 100,000 elements appears | 2,716 ns | 18,154 ns | 6.7x faster | 277 | 8,548 |
| variant: light to dark, 1,000 | 1,465 ns | 10,014 ns | 6.8x faster | 0 | 3,164 |
| use: a button with a handler pressed | 28,852 ns | 431,275 ns | 14.9x faster | 96 | 123,559 |
| pointer: press and release a button | 32,675 ns | 817,662 ns | 25.0x faster | 0 | 125,201 |

## Goals and where they stand

Every goal that was set for this work, with what was measured last (24 December 2026 on an Apple M3 Pro, where no other date or machine is named; what .NET does is of 26 December). "Open" is a
goal that is not reached; none was dropped because of its number.

| Area | Goal | Measured | State |
|---|---|---|---|
| Frames | No scene needs more work than on `main`, all threads counted on a real GPU | Apple M3 Pro, Metal, 26 December: 1.15 to 23.3 times fewer instructions for a picture in all 23 scenes that draw frames, gauntlet 1.40 times, patchwork 7.8 times. By thread, only the render thread of `paragraph` has more (1.779 against 1.764 million, 0.8%). Apple M1, 24 December: 1.13 to 24.9 times | Reached for all threads together, not for the render thread alone in one scene |
| Frames | A frame draws what changed and no more | `moves` draws the 500 of 4,000 tiles that change (3,876 before), `items` 329 of 6,000 elements (5,792 before), `rows` 46,105 of 4.2 million pixels | Reached |
| Frames | No frame of any scene slower than on `main`, the worst one included | Apple M1, Metal: the average frame is shorter in all scenes (1.10x to 20.5x). 99 of 100 frames of the gauntlet are within 34.3 ms (`main` 46.0), of the patchwork within 35.6 (49.1), with band threads within 17.7 (26.5) and 13.1 (24.1). The single slowest frame, middle of the rounds: gauntlet 35.9 ms (47.8), patchwork 36.6 (51.3), with band threads 18.5 (30.2) and 21.7 (27.0) | Reached |
| Frames | No GPU time above `main` | Apple M1: less in every scene, 1.26x to 9.1x; gauntlet 10.6 against 12.7 ms, patchwork 3.9 against 8.9, `list` 1.39 against 1.83 | Reached |
| Frames | 60 frames a second in the application of the comparison, the same program on both sets of packages (22 December) | 57.0, 50.6 and 53.2 frames a second in its three screens; official packages 9.7, 12.1 and 5.4 (4.2x to 9.9x) | Nearly reached |
| Framework | No benchmark of the framework slower than on `main` | Apple M3 Pro, 313 numbers for styles, properties, layout, text and controls: 202 are more than 10% faster, 1.52x on average (geometric mean), the best 326x; none takes longer by more than its tolerance (24 December). Counted line by line on 26 December, without a tolerance, 598 of 744 instruction counts are below `main`, 111 the same, 35 above, most of them by 0.1 to 3% | Open: the 35 lines |
| Framework | No benchmark of the data grid slower than on `main` | Apple M3 Pro, 71 numbers: 44 are more than 10% faster, 1.25x on average (geometric mean), small scrolls up to 2.4x. None is slower, the gate passes | Reached |
| Start | The first window of a .NET application no later than with the official packages | 55.2 against 323.4 ms (5.86x); from the start of the program to the end of a second window 109.7 against 421.1 ms (3.84x). Until the program begins, 26 December: 22.1 against 22.5 ms for a small program, 26.7 against 29.7 for a larger one (before 0.92x) | Reached |
| Start | The first window of a theme twice as fast as with the engine of the original | Fluent 18.9 against 18.1 million instructions (0.96x), Simple 11.1 against 10.9 (0.98x), WinUI 24.7 against 23.3 (0.95x). The second window 1.2x to 1.3x | Open: themes built ahead of time |
| Styles | What happens all the time (pointer, press, focus, selection) at least 1.5x faster than with the engine of the original | Pointer over a button 1.6x, over an item 1.7x, select the next item 2.7x, 1,000 items 3.3x; focus 1.1x, press 1.2x, release 1.1x | Partly reached |
| Styles | The number of rules costs nothing | 10 and 100 rules of one type 78 ns for an element, 1,000 rules 102, 10,000 rules 105; with the engine of the original 1.7 µs, 14.7 µs, 162 µs and 2.2 ms | Reached |
| Styles | To give an element its styles in less than 100 ns, to take them away in less than 50 ns | 74 to 80 ns for a type with rules, 116 ns for the first case with two values, 21 ns where no rule matches; 91 ns to take them away | Reached for most cases of giving, not for taking away |
| Styles | No case slower than with the engine of the original | Of 186 cases, by instructions, 149 are faster, 26 the same, 11 slower (25 at the push before): a class nobody asks for on an element without a rule (0.58x), a local value over a style (0.72x), a text box that is taken away (0.80x), a popup (0.83x), pages of WinUI taken away (0.83x), the first window of WinUI (0.95x) | Open |
| Calls of .NET | No operation slower than with the official packages | Of 135 operations 111 are faster, 3 the same, 21 slower; the middle one is 1.66x faster (26 December; 87, 2 and 29 of 118 on 24 December). Slower are data contexts that change (0.15x to 0.35x), values that are set and taken away (0.42x to 0.73x), making an element (0.52x to 0.60x), the first way down a new page (0.56x to 0.63x) and a bitmap (0.59x) and the way up past all elements (0.84x); the other six are reads that differ by less than 1 ns | Open |
| Calls of .NET | An element is made no slower than with the official packages | 100 against 56 ns (0.56x), a button 104 against 62 (0.60x), least of three turns, with five values 203 against 325 ns (1.6x faster). It takes 128 instead of 1,080 bytes of .NET, so with the work of the collector it is 2,406 against 4,758 instructions (26 December) | Open |
| Calls of .NET | A change of a property reaches those who hear it at half the cost | A value nobody hears 10 against 36 ns (3.6x), one that is heard 23 against 38 ns (1.6x), a brush 37 against 116 ns (3.1x), a class that turns three values 93 against 169 ns (1.8x) | Reached against the official packages; not measured apart from the rest |
| Calls of .NET | Bindings no slower than with the official packages | A number 50 against 150 ns (3.0x), a text 76 against 166 ns (2.2x); before this work a text took 627 ns. A stronger value over a bound one, and away again, is slower: 313 against 227 ns (0.73x) | Reached but for one case |
| Calls of .NET | Selection no slower than with the official packages | Select the next item 2.9 against 17.0 µs (5.9x), an item of a list 276 against 487 ns (1.8x); before this work 2,456 ns | Reached |
| Values by key | A change of the theme variant and of what is looked up by key at least 2x faster | 1,000 elements 1.47 against 10.0 µs (6.8x), 10,000 elements 2.74 against 14.7 µs (5.4x); a value by key in a style 1.8x; the scene `theme_switch` 1.62x (a frame on Metal, Apple M1) against `main` | Reached against the official packages |
| Transitions | A running transition is a row of one table for each clock, at least 3x fewer instructions for a change | The first step is done: the values of an animation are read by .NET without a call. A transition that starts takes 258 against 303 ns (1.2x faster, 0.42x on 24 December) | Open |
| TreeDataGrid | Its first display no slower than with the official packages (20 December, not measured again) | 10.48 against 8.80 million instructions (0.84x), from 11.65 | Open |
| TreeDataGrid | Its scrolling no slower than with the official packages (20 December, not measured again) | 16 of 22 benchmarks faster, up to 7.7x; scrolling by whole columns 8 to 11% slower | Partly reached |
| C ABI | Each new way over the boundary at least 3x faster in its case, or it is left out | Lists of rows 1.06x to 1.7x, reads of values in memory and half the bytes for an element below 3x: all three left out. Events as records: not decided | Decided for three of four |
| Memory | No scene needs more memory than on `main` | Apple M1, after the frames: gauntlet 170 against 226 MB, patchwork 380 against 541, still wall 1,209 against 1,733; the start of 58,696 tiles 1,191 against 1,709 MB. No scene is above `main` by more than 0.7% | Reached |
| Size | The whole library for macOS arm64 below 25 MB, stripped | 33.3 MB with optimization across all crates, 36.2 MB before it | Open |
| Size | A complete trimmed application about 22.5 MB, .NET included | Not reached: the official packages make 24.5 MB, and 34.7 MB with native libraries for two processors | Open |
| Size | FerroUI in a .NET application no more than 1.25x of a hello world in Rust | Not measured on this state | Open |
| Size | A hello world in Rust no larger than on `main` | 9.13 against 9.80 MB, stripped, with the theme and without Skia (9,129,160 and 9,795,448 bytes), 8.96 against 9.60 MB without the theme (26 December) | Reached |
| Code | Handwritten C# about 4,000 lines | 7,923, from 43,983 | Open |
| Code | Linked official C# below 45,000 lines, each file with its reason | 19,548 lines in 311 files, from 109,854; none without a reason | Reached |
| Style engine as proven | The same values and the same notifications as the engine of the original | 0 of 3,000 random histories differ in a value; 4 of 3,000 differ in the order of notifications, 16 of 3,000 where looked-up values are shared, 0 of 1,200 with lists of templates | Values reached, order open |

### Where this branch is worse than main

`scripts/perf/gate.py` with the suites `gauntlet` and `frames`, on an Apple M1 with Metal, `main` at `23c0c29a3d` against `9754ca7a52`, 24 December 2026. The gate compares 1,123 numbers. 767 are better than on `main`, 326 the same, 15 are worse by more than their tolerance, and for 15 the rounds lay too far apart to count (all of them the same or better than on `main` in the middle), so **the gate does not pass**. No scene takes longer for a frame, more time on the GPU or more memory than on `main`, no start is slower, and in the four large scenes the single slowest frame is shorter too. At the pace of a display the patchwork misses 11 refreshes instead of 9, which is within the tolerance of 3 and not better either; the gauntlet and `rows` miss none (15 and 447 on `main`). At the last push 24 lines were worse. The 15 lines have six causes:

| Where | main | This branch | Cause | State |
|---|---:|---:|---|---|
| Patchwork: 9 to 13% of the frames count as spikes (three lines) | 0 | 21 to 32 of 240 frames | A frame counts as a spike when it takes much longer than the middle one. The average one went from 35.4 to 9.5 ms, with band threads from 15.4 to 4.0. 99 of 100 frames are within 35.6 instead of 49.1 ms, with band threads within 13.1 instead of 24.1, and the slowest one takes 36.6 instead of 51.3 and 21.7 instead of 27.0 | Follows from the gain |
| `cards` with three band threads: command buffers for a frame (one line) | 1.86 (Apple M3 Pro; 2.0 in the run of the gate) | 2.05 (2.6 in the run of the gate) | One of them is that of the harness. On `main` 17 of 240 frames do not reach the screen, and those that do have 2.00; here all 240 do. 12 of 240 have a third one: the bands of the frame before are sent by themselves when it took 4 ms or longer to record, so that the GPU does not wait for the frame that is recorded. The frame takes 7.0 instead of 28.9 ms | Worse, by design |
| Patchwork, `rows` and gauntlet: command buffers for a frame (four lines) | 2.0 to 2.8 | 2.2 to 3.2 | The bands of the frame before had one of their own in almost every frame, and each surface that is drawn for a frame was sent when its drawing ended. Both go with the frame since `9d9468f543`: 2.00 to 2.54, and 2.02 to 2.81 on `main` (Apple M3 Pro) | Repaired after this run; not repeated on the M1 |
| Patchwork with three band threads: memory that is added during the frames (two lines) | 22.4 and 3.5 MB | 34.5 and 18.9 MB | About 37 lines get an image of their own in one frame, some 150 frames after the start, and each had a command buffer that kept its memory until the GPU was done. They go with the frame since `9d9468f543`. On an Apple M3 Pro the second half of the frames adds 8 MB, before 24 and on `main` 15. All frames together add 17 MB, before 27; on `main` nothing is left of it, which gives back some 30 MB of its start in the first frames. It ends at 688 MB, `main` at 857 | The late growth is repaired; all growth is still above `main`, the total 20% below. Not repeated on the M1 |
| Gauntlet with three band threads, the render thread alone | 56.1 M | 58.5 M | Joining short texts is done there and saves more in the band threads. All threads together: 1.33x fewer, and the frame takes 11.4 instead of 16.1 ms. The render thread destroyed the pictures of the frame before, too; the band threads do it since `743f11c7e7`: 60.2 M, before 62.1 and on `main` 61.8 (Apple M3 Pro, built without optimization across the crates) | Below `main` on the M3 Pro; not repeated on the M1 |
| `pile` without a surface, the UI thread alone | 40,032 | 43,505 instructions | The changed places of a frame are found before it is drawn. The whole frame takes 1.32x fewer instructions on Metal and 1.47x less time | By design |
| `paragraph` (the render thread, two lines) and `recolor` (the UI thread) | 0.62 and 0.49 ms | 0.84 and 0.61 ms | macOS gives the lighter program the small cores of the M1. The work is 33% and 54% less, and the whole frames take 3.05 instead of 3.34 and 4.72 instead of 7.17 ms. With both programs on the small cores a frame of `paragraph` takes 5.6 against 8.6 ms (measured on an earlier state) | Of the system |

**Counted since, on 26 December 2026**, on an Apple M3 Pro with Metal, `main` at `23c0c29a3d` against `cb011343b0`: millions of instructions of all threads for a frame, and the factor of the
thread that draws and of the thread of the interface alone. Without a surface no count of any scene is above `main`; with one, the drawing thread of `paragraph` is, by 0.8%.
Building the page of `paragraph` takes 0.3% more.

| Scene | main | This branch | Factor | Thread that draws | Thread of the interface |
|---|---:|---:|---|---|---|
| `rows` | 963.3 | 41.4 | 23.3x | 62.4x | 2.53x |
| `patchwork` | 318.4 | 40.8 | 7.80x | 12.2x | 2.13x |
| `reorder` | 26.6 | 3.76 | 7.08x | 8.16x | 7.19x |
| `moves` | 228.5 | 64.8 | 3.53x | 3.61x | 1.61x |
| `wall+clock` | 2.35 | 0.74 | 3.18x | 5.38x | 1.33x |
| `list` | 2.30 | 0.87 | 2.65x | 3.98x | 1.53x |
| `recolor` | 14.0 | 6.33 | 2.21x | 2.44x | 1.26x |
| `wall` | 5.96 | 2.73 | 2.18x | 2.37x | 1.24x |
| `wall+pointer` | 5.98 | 2.77 | 2.16x | 2.34x | 1.46x |
| `grow` | 5.39 | 2.65 | 2.03x | 2.17x | 1.38x |
| `text` | 60.4 | 33.5 | 1.81x | 2.02x | 1.62x |
| `cards` | 164.9 | 104.2 | 1.58x | 1.60x | 1.39x |
| `items` | 65.7 | 42.3 | 1.55x | 1.61x | 1.33x |
| `transforms` | 35.8 | 23.7 | 1.51x | 1.52x | 1.25x |
| `theme_switch` | 20.0 | 13.8 | 1.45x | 1.57x | 1.38x |
| `paragraph` | 14.9 | 10.3 | 1.44x | 0.99x | 1.55x |
| `lines` | 36.6 | 26.2 | 1.40x | 1.82x | 1.09x |
| `pile` | 2.79 | 1.99 | 1.40x | 1.42x | 2.51x |
| `gauntlet` | 291.0 | 208.3 | 1.40x | 1.41x | 1.22x |
| still wall+pointer | 1.56 | 1.17 | 1.34x | 1.28x | 2.54x |
| start of controls, the first frame | 594.3 | 483.5 | 1.23x | - | - |
| start of tiles, the first frame | 9,699.8 | 7,925.7 | 1.22x | - | - |
| still wall | 1.34 | 1.12 | 1.20x | 1.32x | 1.27x |
| `width` | 0.58 | 0.50 | 1.16x | 1.20x | 1.17x |
| `deep` | 6.74 | 5.85 | 1.15x | 1.11x | 1.36x |

Single steps can still be dearer (counted in the state before, `f35c462899`). Moving the focus from one control to the next takes the drawing thread 138,689 instead of 125,093 instructions with 20 controls and 161,512 instead of 144,395 with 80
in the middle, and a box that is checked among 100 takes 190,091 instead of 187,359. The thread of the interface takes 1.6x to 2x fewer in all three. The repair is written and counted (1.25x to 1.55x fewer than
`main`, no step above it) and is being tested.

The benchmarks of the framework and of the data grid ran on an Apple M3 Pro, the last ones at `cdacf9cb7b`. The data grid passes: 44 of 71 numbers are more than 10% faster, none is slower. Of the 313 numbers of the
framework 202 are more than 10% faster and none takes longer by more than its tolerance. Two need more instructions: `UntypedRoutes.bind_untyped` with a brush (+3.4%, in 2% less time), as writes of all kinds of handles
share one piece of code, which made them 1.7 to 2 times faster, and `BoxedCompare.different_type` (+9.4%, 3 instructions), as values of one type are compared first, which made those 1.6 to 1.8 times faster.
Both are repaired since: 936 / 748 and 64.2 / 64.2 instructions on `main` and here. A count line by line without a tolerance (26 December, 744 lines) has 598 below `main`, 111 the same and 35 above. The
largest of those are a transition that is made (0.72x), events that go through handlers of a class (0.96x), a list that is written over an equal one (0.56x) and boxed values read by the handle of a
property (0.97x to 0.99x).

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
(`benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> start`), a process of its own for each turn, the middle of 24 turns
in milliseconds:

| Until | Official | Ours | Factor | Official, compiled ahead | Ours, compiled ahead | Factor |
| --- | --- | --- | --- | --- | --- | --- |
| the program begins | 21.3 | 23.0 | 0.93x | 22.1 | 23.9 | 0.92x |
| the application is set up, from there | 73.2 | 32.8 | 2.23x | 31.3 | 22.7 | 1.38x |
| the first window is shown and closed, from there | 354.9 | 60.4 | 5.88x | 119.0 | 25.3 | 4.70x |
| a second window is shown and closed, from there | 11.5 | 3.2 | 3.59x | 7.6 | 3.7 | 2.05x |
| all of it | 462.0 | 120.0 | 3.85x | 179.8 | 75.1 | 2.39x |

All columns are of 25 December, with .NET and its compiler of version 11.0.1 and a library of commit `c04f10cf21`. **The program has changed since the
table before this one**: both sides are compiled from the same text now, where ours had two commands more, and refer to the
same packages. Before, the program began after 20.4 and 22.1 ms and was set up in 20.8 and 27.2 ms when compiled ahead. What is
better in the first row is no gain of the library: ours from its old text begins after 23.1 ms in the same turns.

*Compiled ahead* is what an application gets with `PublishReadyToRun`: the assemblies have machine code beside their own,
which `ahead.sh` makes for the measurement, of all assemblies of both programs. Compiling them together gives no more than
each for itself. The compiler has to be of the version of .NET the program runs with: with another one the code is thrown away, which was the reason for the
27.2 ms. The time before the program begins was slower than with the official packages, in 21 of 24 turns; the state after that is in the next table.

What .NET compiles before the first line is a part of that: `HelloWorld` compiled 26 methods until then, `Main` among them, where it is one with the official
packages. Since 26 December it is `Main` alone here too: the assemblies say what FerroUI has to know of them at their first use. That moves the work behind the first
line and does not save it. The middle of 30 starts in turns, a library of commit `86962440b5`, at a load of 14 to 20, where the instructions say more than the times:

| Program | Until | Official, million instructions | Before | Now | Official, ms | Before | Now |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `HelloWorld` | the first line | 201.5 | 209.5 | 199.1 | 22.5 | 23.7 | 22.1 |
| `HelloWorld` | the first frame | 3,785.1 | 1,500.5 | 1,497.6 | 462.7 | 205.8 | 199.8 |
| `EveryControl` | the first line | 203.7 | 210.0 | 199.9 | 29.6 | 27.0 | 26.2 |
| `EveryControl` | the first frame | 8,370.5 | 2,312.5 | 2,316.5 | 904.8 | 289.0 | 292.4 |
| `Contacts` | the first line | 204.1 | 210.5 | 201.0 | 29.7 | 30.1 | 26.7 |
| `Contacts` | the first frame | 5,371.4 | 2,150.2 | 2,151.7 | 636.0 | 286.3 | 279.8 |

*Before* is the state with 16 methods. Start by start, the first frame of `EveryControl` takes 4.3 million instructions more than before and that of `Contacts` 3.3 million (0.2%), which is
inside the scatter of the starts (95%: -1.2 to +7.6 and -0.6 to +7.4). A trimmed `HelloWorld` begins after 271 million instead of 294 and draws its first frame after 1,835 in both.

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
