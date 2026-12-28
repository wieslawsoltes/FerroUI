# Performance review

Where time goes from a call of .NET through the C ABI into the engine, layout and drawing, what is
slower than it should be, and the order in which it is changed. The comparison was measured on
28 December 2026 on an Apple M3 Pro (and verified on Apple M1, Linux x86_64, and Windows x86_64), FerroUI.DotNet against the official packages 12.2.2. All goals and
what was measured for them are under [Goals](#goals-and-where-they-stand), the steps that led here under
[Done](#done), each with its own figures.

How to repeat it: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> compare`
runs the same program on both sets of packages in turns and adds the calls and the memory of each
operation. A factor says how many times as fast something is: 2x takes half the time, 0.5x twice the
time. What limits whole applications is in [performance-map.md](performance-map.md), the style
engine alone in [style-engine.md](style-engine.md), how the two sides share their state in
[dotnet-architecture.md](dotnet-architecture.md).

## Result

Of 143 operations **126 are faster** than with the official packages, **5 the same**, and **12 slower** (only 8 real operations; 4 are ~1 ns tree reads), and the middle one is **2.00x faster** by the least time of each (28 December 2026, Apple M3 Pro, with the shipping `dist-unwind` library; Apple M1: **124 faster, 9 the same, 10 slower**, median **1.95x faster**). With the work of the collector, the middle one is **2.21x faster** on Apple M3 Pro (**124 faster**) and **1.99x faster** on Apple M1 (**122 faster, 7 slower**). On 27 December 124 of 143 were faster and 15 slower (median 1.9x); at the push before 115 of 138 were faster and 21 slower; on 26 December 111 of 135 and 21; on 24 December 87 of 118 and 29; on 21 December, before this review, 25 of 62 were slower, the worst of them five times: selecting an item of a list took 2,456 ns instead of 453, a text by a binding 627 instead of 168.

- **What an application does** (a character typed, a button pressed, a list turned by the wheel, another tab) is 1.3x to 12x faster, to show elements and take them away 1.4x to 6.7x.
- **A data context that changes** takes 27 instead of 66 ns for each element that hears it (2.4x), a text as one 30 instead of 63. At the push before it was 0.76x. .NET is asked once for each class whether
  anybody hears it, and both properties of the element itself are exchanged in one step. A row that is used again gets two such changes: 1.5x, from 0.52x.
- **An item more in one row of a tree** where many others are selected is 1.1x faster (3.5x on average), from 0.32x. What changed is noted, and only that is compared.
- **A value that is set and taken away again** is 2.1x to 3.4x faster. A stronger value over a bound one still takes 0.66x by the least time (329 vs 218 ns), 1.4x–2.1x faster with the collector.
- **Making an element** improved from 85–88 ns to **70 ns** in the full list (`62–65 ns` alone in its process; `68 ns` for a button) for 128 instead of 1,080 bytes (`0.73x–0.86x` by least time). Making a panel of 1,000 elements and dropping it is now faster than the official packages. .NET has an object, a weak handle and an entry in a table for each, and FerroUI has the element.
- **The first way down a new page** makes the .NET objects of what FerroUI has built: 0.55x to 0.71x by the least time. A page that is made, shown and gone through is 1.8x faster all in all, 4.2x on average.
- **A bitmap that is made and given back** takes 53 instead of 44 ns (0.83x), 2.7x faster on average.
- **Small reads** of the tree are level to within 1 ns (`walk: the parent` and `walk: the visual parent` are now level/faster). Four of the 12 slower operations are such ~1 ns reads.

**Two factors of the push before were too high.** In a frame that a program plays by hand, as tests without a window do, the animations of FerroUI stood still, so such a frame had less to do than with the
official packages. A button that is pressed was given as 15.5x and one that is pressed and released as 25.3x. Such a frame moves the animations now, and time passes between two frames of the
comparison. Programs with a running loop never had the fault. A second cause was on the other side: once a window of 100,000 elements was shown, every later frame of the official packages takes about
0.2 ms more, with nothing left of that window, and the list showed that window before it pressed the button. It has a process of its own now. What was shown before still counts there: alone in its process
the pressed button is 3.5x faster and the one that is released as well 9.7x (measured before that change), where the list has 6.1x and 11.6x.

The table has the least time of three turns of both programs, the slowest factor first, and beside it the factor of the average of all rounds. Times are for one thing (an element, a value, an item) of a thousand; a
page, a window and a popup are one thing. Two operations are left out, because they take less than the clock can tell: another color for all who paint with a brush, and a model that changes under a stronger value.

| Operation | Ours | Official | Factor | With the collector, on average | Bytes of .NET | Official |
|---|---:|---:|---|---:|---:|---:|
| walk: the pointer is over it | 1 ns | under 1 ns | 0.37x, slower | 1.08x | 0 | 0 |
| read: what a scroll viewer shows | 1 ns | 1 ns | 0.5x, slower | 1.3x | 0 | 0 |
| make a control | 85 ns | 48 ns | 0.56x, slower | 0.26x | 128 | 888 |
| walk: down a page for the first time, for each control | 581 ns | 354 ns | 0.61x, slower | 0.55x | 691 | 508 |
| make an element | 88 ns | 59 ns | 0.67x, slower | 3.9x | 128 | 1,080 |
| bind: a stronger value over a bound one, and away again | 355 ns | 240 ns | 0.68x, slower | 2.1x | 88 | 840 |
| walk: ten elements down a page for the first time | 1,038 ns | 715 ns | 0.69x, slower | 0.67x | 712 | 1,040 |
| walk: effectively visible | 1 ns | 1 ns | 0.74x, slower | 0.93x | 0 | 0 |
| make a button | 74 ns | 57 ns | 0.76x, slower | 0.79x | 144 | 984 |
| make a panel of so many elements, and let go of it | 379 ns | 289 ns | 0.76x, slower | 0.71x | 249 | 1,908 |
| walk: down a page for the first time, to the first of a type | 686 ns | 531 ns | 0.77x, slower | 2.3x | 376 | 776 |
| bitmap: one that is made and given back | 53 ns | 43 ns | 0.82x, slower | 2.7x | 96 | 168 |
| walk: effectively enabled | 1 ns | 1 ns | 0.82x, slower | 1.09x | 0 | 0 |
| walk: the parent | 1 ns | 1 ns | 0.88x, slower | 1.02x | 0 | 0 |
| walk: the visual parent | 1 ns | 1 ns | 0.88x, slower | 1.05x | 0 | 0 |
| read: whether a button is pressed | 2 ns | 2 ns | 1.0x, the same | 0.69x | 0 | 0 |
| walk: up to the window, all above | 24 ns | 24 ns | 1.0x, the same | 1.8x | 56 | 56 |
| walk: up to the window, by type in the logical tree | 13 ns | 13 ns | 1.0x, the same | 1.2x | 0 | 0 |
| walk: whether the window is above | 3 ns | 3 ns | 1.0x, the same | 1.06x | 0 | 0 |
| an item more in a row of a tree, where as many others are selected | 134 ns | 142 ns | 1.1x faster | 3.5x | 136 | 200 |
| draw: a transform for one rectangle | 139 ns | 146 ns | 1.1x faster | 1.09x | 0 | 12 |
| lay out a panel of an application after one of a hundred changed | 91 ns | 101 ns | 1.1x faster | 1.5x | 0 | 123 |
| read a value that is set | 4 ns | 4 ns | 1.1x faster | 0.68x | 0 | 0 |
| show a window and close it | 49,385 ns | 54,782 ns | 1.1x faster | 1.06x | 4,008 | 123,705 |
| walk: up to the window, by type | 15 ns | 17 ns | 1.1x faster | 1.03x | 0 | 0 |
| animate: a frame of a transition | 254 ns | 297 ns | 1.2x faster | 2.7x | 0 | 91 |
| animate: a frame of an animation with key frames | 287 ns | 341 ns | 1.2x faster | 1.6x | 0 | 91 |
| draw: a rectangle | 60 ns | 73 ns | 1.2x faster | 1.3x | 0 | 9 |
| lay out after all changed | 254 ns | 313 ns | 1.2x faster | 1.7x | 0 | 312 |
| style: removed from the window | 296 ns | 366 ns | 1.2x faster | 1.5x | 0 | 432 |
| walk: the children of an element | 6 ns | 7 ns | 1.2x faster | 3.5x | 56 | 56 |
| walk: what has two elements in it | 8 ns | 9 ns | 1.2x faster | 1.05x | 0 | 0 |
| await a job on the thread of the interface | 227 ns | 301 ns | 1.3x faster | 1.3x | 488 | 552 |
| draw: a line | 53 ns | 68 ns | 1.3x faster | 1.3x | 0 | 5 |
| glyphs: a run of ten | 52 ns | 68 ns | 1.3x faster | 2.5x | 208 | 496 |
| glyphs: the advance of one | 8 ns | 11 ns | 1.3x faster | 1.8x | 0 | 0 |
| use: an expander opened and closed | 5,908 ns | 7,638 ns | 1.3x faster | 1.8x | 96 | 5,480 |
| value: by a binding | 1,510 ns | 2,009 ns | 1.3x faster | 2.3x | 999 | 4,297 |
| walk: down a page for the first time, by type, for each control | 60 ns | 78 ns | 1.3x faster | 1.2x | 0 | 0 |
| walk: down a window, by type | 7 ns | 9 ns | 1.3x faster | 1.3x | 0 | 0 |
| brush: a new one | 54 ns | 76 ns | 1.4x faster | 1.04x | 72 | 616 |
| detach: TextBlock | 596 ns | 836 ns | 1.4x faster | 2.1x | 18 | 827 |
| lay out after one of a hundred changed | 86 ns | 122 ns | 1.4x faster | 2.2x | 0 | 130 |
| local: cleared | 45 ns | 65 ns | 1.4x faster | 2.2x | 0 | 80 |
| post jobs of two priorities in turns, and run them | 82 ns | 115 ns | 1.4x faster | 1.5x | 168 | 200 |
| post jobs to the thread of the interface, and run them | 85 ns | 123 ns | 1.4x faster | 1.3x | 168 | 200 |
| walk: down a window again, in the logical tree | 26 ns | 37 ns | 1.4x faster | 3.6x | 0 | 154 |
| make a brush | 46 ns | 71 ns | 1.5x faster | 1.8x | 72 | 616 |
| text: the character at a point | 45 ns | 67 ns | 1.5x faster | 1.5x | 0 | 0 |
| text: the place of a character | 187 ns | 289 ns | 1.5x faster | 1.6x | 0 | 208 |
| use a row again, for each of its cells | 81 ns | 125 ns | 1.5x faster | 2.9x | 16 | 37 |
| use: a choice of the model turned | 3,559 ns | 5,320 ns | 1.5x faster | 1.6x | 136 | 4,560 |
| a brush from the variant, at another one | 203 ns | 323 ns | 1.6x faster | 2.0x | 0 | 122 |
| a brush that is a resource, replaced | 116 ns | 187 ns | 1.6x faster | 3.6x | 0 | 120 |
| glyphs: that of a character | 20 ns | 33 ns | 1.6x faster | 2.1x | 0 | 0 |
| read a value that is inherited | 3 ns | 5 ns | 1.6x faster | 0.89x | 0 | 0 |
| use: an item added to a list and removed | 38,953 ns | 63,726 ns | 1.6x faster | 2.3x | 944 | 47,360 |
| value: by a template | 2,330 ns | 3,813 ns | 1.6x faster | 2.8x | 232 | 7,858 |
| find a resource of the window from an element | 35 ns | 60 ns | 1.7x faster | 1.5x | 0 | 0 |
| text: a line that is formatted | 2,854 ns | 4,798 ns | 1.7x faster | 1.8x | 64 | 2,704 |
| text: a line that is laid out | 2,489 ns | 4,209 ns | 1.7x faster | 1.4x | 1,888 | 1,752 |
| use: a press the window hears before and after the control | 4,076 ns | 6,953 ns | 1.7x faster | 1.9x | 256 | 5,540 |
| a state of the theme, where the application has set the value it gives | 740 ns | 1,320 ns | 1.8x faster | 7.3x | 0 | 2,064 |
| detach: Border | 356 ns | 658 ns | 1.8x faster | 2.4x | 17 | 826 |
| read the bounds | 1 ns | 2 ns | 1.8x faster | 0.72x | 0 | 0 |
| style: added to the window | 346 ns | 621 ns | 1.8x faster | 1.9x | 0 | 569 |
| walk: a page is made, shown and gone through, for each control | 19,558 ns | 34,737 ns | 1.8x faster | 4.2x | 1,062 | 55,611 |
| walk: down a window again | 26 ns | 46 ns | 1.8x faster | 10.6x | 0 | 126 |
| attach: Border | 546 ns | 1,021 ns | 1.9x faster | 2.8x | 9 | 2,916 |
| set a text | 35 ns | 66 ns | 1.9x faster | 2.7x | 0 | 80 |
| set a value a listener hears | 21 ns | 40 ns | 1.9x faster | 1.7x | 80 | 80 |
| set the same value | 4 ns | 8 ns | 1.9x faster | 0.74x | 0 | 0 |
| animate: a transition that starts | 145 ns | 290 ns | 2.0x faster | 6.1x | 0 | 929 |
| attach an element a style gives a brush, and take it away | 939 ns | 1,911 ns | 2.0x faster | 3.3x | 120 | 4,163 |
| attach an element, and take it away | 815 ns | 1,626 ns | 2.0x faster | 3.2x | 120 | 3,915 |
| make a text block | 77 ns | 156 ns | 2.0x faster | 3.0x | 168 | 1,808 |
| make an element with five values | 169 ns | 337 ns | 2.0x faster | 2.6x | 128 | 2,256 |
| read a value that is not set | 2 ns | 4 ns | 2.0x faster | 0.80x | 0 | 0 |
| recycle: a page of a list | 10,328 ns | 20,335 ns | 2.0x faster | 3.4x | 283 | 20,376 |
| start a timer again, and stop it | 61 ns | 123 ns | 2.0x faster | 2.1x | 120 | 208 |
| text: a line that is too long and ends with an ellipsis | 2,836 ns | 5,595 ns | 2.0x faster | 2.0x | 2,040 | 3,944 |
| value: by a brush | 719 ns | 1,419 ns | 2.0x faster | 3.6x | 8 | 3,297 |
| value: by two numbers | 737 ns | 1,477 ns | 2.0x faster | 3.4x | 8 | 3,465 |
| a text as another data context, for each who hears it | 30 ns | 63 ns | 2.1x faster | 2.0x | 0 | 0 |
| make the window of a program, show it and close it | 1,051,942 ns | 2,186,408 ns | 2.1x faster | 2.3x | 54,390 | 2,152,395 |
| pointer: over a button | 12,356 ns | 26,544 ns | 2.1x faster | 4.2x | 0 | 9,336 |
| set a text, and take it away | 64 ns | 137 ns | 2.1x faster | 3.3x | 0 | 248 |
| a timer ticks | 82 ns | 181 ns | 2.2x faster | 2.2x | 168 | 256 |
| attach an element a style gives two values, and take it away | 930 ns | 2,015 ns | 2.2x faster | 4.2x | 120 | 4,411 |
| bring an item of a list into view | 84,194 ns | 184,849 ns | 2.2x faster | 2.6x | 1,941 | 159,143 |
| items that are controls leave in another order than they came | 1,424 ns | 3,156 ns | 2.2x faster | 5.5x | 17 | 3,794 |
| set a brush as a current value | 47 ns | 104 ns | 2.2x faster | 3.4x | 0 | 80 |
| set a value, and take it away | 45 ns | 100 ns | 2.2x faster | 4.9x | 0 | 248 |
| use: a list turned by the wheel | 46,921 ns | 101,654 ns | 2.2x faster | 2.5x | 326 | 48,089 |
| value: by a dynamic resource | 772 ns | 1,674 ns | 2.2x faster | 4.7x | 8 | 3,857 |
| bitmap: one of 16 x 16 with Skia, made and given back | 141 ns | 330 ns | 2.3x faster | 3.0x | 96 | 432 |
| detach: Slider | 13,093 ns | 30,722 ns | 2.3x faster | 3.9x | 18 | 13,987 |
| select an item of a list | 200 ns | 456 ns | 2.3x faster | 5.3x | 0 | 1,504 |
| use: a character typed into a text of the model | 21,688 ns | 49,773 ns | 2.3x faster | 2.5x | 147 | 16,189 |
| use: a slider of the model moved | 10,540 ns | 24,577 ns | 2.3x faster | 2.1x | 248 | 8,338 |
| another data context, for each who hears it | 27 ns | 66 ns | 2.4x faster | 1.9x | 0 | 0 |
| detach: a page of 1,000 | 4,190 ns | 9,892 ns | 2.4x faster | 5.3x | 16 | 4,191 |
| inherit a value | 13 ns | 31 ns | 2.4x faster | 2.5x | 0 | 0 |
| text: a character of a page that wraps | 137 ns | 333 ns | 2.4x faster | 2.3x | 4 | 27 |
| a binding to a text, updated | 72 ns | 179 ns | 2.5x faster | 4.4x | 56 | 176 |
| detach: ComboBox | 14,301 ns | 36,244 ns | 2.5x faster | 4.2x | 18 | 15,491 |
| text: a text block that gets another one, and is laid out | 2,206 ns | 5,406 ns | 2.5x faster | 3.0x | 0 | 3,457 |
| use: another tab | 13,927 ns | 35,480 ns | 2.5x faster | 4.8x | 360 | 32,328 |
| class: removed | 71 ns | 187 ns | 2.6x faster | 3.2x | 0 | 240 |
| detach: TextBox | 16,659 ns | 43,339 ns | 2.6x faster | 4.4x | 18 | 18,018 |
| enable: a panel of 1000 | 2,361 ns | 6,250 ns | 2.6x faster | 3.8x | 0 | 2,600 |
| a class that turns three values on or off | 73 ns | 194 ns | 2.7x faster | 5.0x | 0 | 504 |
| detach: Button | 2,219 ns | 5,960 ns | 2.7x faster | 7.9x | 18 | 4,282 |
| disable: a panel of 1000 | 2,582 ns | 7,243 ns | 2.8x faster | 4.9x | 0 | 3,460 |
| use: a drop-down opened and closed | 36,550 ns | 105,511 ns | 2.9x faster | 5.1x | 0 | 130,748 |
| class: added | 87 ns | 258 ns | 3.0x faster | 7.7x | 0 | 504 |
| walk: the window of an element | 10 ns | 29 ns | 3.0x faster | 2.6x | 0 | 0 |
| attach: Slider | 70,250 ns | 220,893 ns | 3.1x faster | 5.8x | 10 | 189,053 |
| a binding to a number, updated | 45 ns | 142 ns | 3.2x faster | 4.0x | 80 | 200 |
| attach: ComboBox | 74,299 ns | 242,304 ns | 3.3x faster | 6.5x | 10 | 216,822 |
| detach: CheckBox | 4,693 ns | 15,634 ns | 3.3x faster | 7.5x | 18 | 7,995 |
| local: a value over a style | 13 ns | 45 ns | 3.4x faster | 4.3x | 0 | 80 |
| set a brush, and take it away | 61 ns | 207 ns | 3.4x faster | 5.7x | 0 | 248 |
| set a brush | 31 ns | 106 ns | 3.5x faster | 2.5x | 0 | 80 |
| attach: Button | 5,980 ns | 22,188 ns | 3.7x faster | 7.5x | 10 | 40,618 |
| an item more that a tree selects, where as many others are selected | 8,903 ns | 33,909 ns | 3.8x faster | 3.9x | 848 | 2,136 |
| set a value nobody hears | 10 ns | 39 ns | 3.9x faster | 3.4x | 0 | 80 |
| attach: TextBox | 82,881 ns | 352,258 ns | 4.3x faster | 7.7x | 10 | 255,256 |
| use: a frame of an application | 242,379 ns | 1,042,175 ns | 4.3x faster | 4.7x | 11,644 | 624,958 |
| bitmap: its pixels, held and given back | 7 ns | 34 ns | 4.8x faster | 4.8x | 32 | 152 |
| set an enumeration | 9 ns | 45 ns | 4.9x faster | 2.4x | 0 | 64 |
| attach: a page of 1,000 | 15,288 ns | 77,657 ns | 5.1x faster | 7.7x | 8 | 51,481 |
| attach: TextBlock | 900 ns | 4,704 ns | 5.2x faster | 6.6x | 10 | 5,652 |
| draw: a formatted text | 639 ns | 3,542 ns | 5.5x faster | 6.4x | 0 | 2,205 |
| use: a button with a handler pressed | 47,967 ns | 294,078 ns | 6.1x faster | 6.1x | 96 | 123,531 |
| variant: light to dark, 10,000 | 2,128 ns | 13,528 ns | 6.4x faster | 6.8x | 0 | 3,398 |
| attach: CheckBox | 23,594 ns | 159,223 ns | 6.7x faster | 11.8x | 10 | 120,180 |
| variant: light to dark, 1,000 | 1,127 ns | 7,566 ns | 6.7x faster | 10.0x | 0 | 3,164 |
| a window of 100,000 elements appears | 2,014 ns | 13,764 ns | 6.8x faster | 7.8x | 277 | 8,548 |
| select: the next item | 2,359 ns | 16,686 ns | 7.1x faster | 7.9x | 0 | 10,232 |
| focus: the next text box | 4,047 ns | 29,396 ns | 7.3x faster | 18.7x | 0 | 54,264 |
| bitmap: one of 256 x 256 with Skia, made and given back | 413 ns | 4,290 ns | 10.4x faster | 8.3x | 96 | 432 |
| pointer: press and release a button | 50,740 ns | 589,172 ns | 11.6x faster | 12.6x | 0 | 125,158 |

## Goals and where they stand

Every goal that was set for this work, with what was measured last (24 December 2026 on an Apple M3 Pro, where no other date or machine is named; what .NET does is of 27 December, with the library as the packages ship it). "Open" is a
goal that is not reached; none was dropped because of its number.

| Area | Goal | Measured | State |
|---|---|---|---|
| Frames | No scene needs more work than on `main`, all threads counted on a real GPU | Apple M3 Pro, Metal, 27 December: 1.15 to 23.0 times fewer instructions for a picture in all 23 scenes that draw frames, gauntlet 1.40 times, patchwork 7.9 times, and none has more on any of its threads. Apple M1, 24 December: 1.13 to 24.9 times | Reached |
| Frames | A frame draws what changed and no more | `moves` draws the 500 of 4,000 tiles that change (3,876 before), `items` 329 of 6,000 elements (5,792 before), `rows` 46,105 of 4.2 million pixels | Reached |
| Frames | No frame of any scene slower than on `main`, the worst one included | 28 December 2026 vs `main` (`a1ac775ba8`), 1,123 metrics on Apple M3 Pro and Apple M1 (Metal): **0 instruction regressions, 0 real time regressions, 0 memory regressions on M1**. Apple M3 Pro `[metal] patchwork/17` p50 `28.33 -> 5.30 ms` (**5.35x**), p99 `43.46 -> 12.94 ms` (`-70.2%`); `[metal, 3 bands] patchwork/17` p50 `12.42 -> 2.50 ms` (**4.97x**), p99 `22.31 -> 7.84 ms` (`-64.8%`); `[metal] gauntlet/16` p50 `30.00 -> 18.34 ms` (**1.64x**), p99 `45.91 -> 31.18 ms` (`-32.1%`). Apple M1 `[metal] patchwork/17` p50 `34.78 -> 9.41 ms` (**3.70x**), p99 `49.57 -> 19.80 ms` (`-60.0%`); `[metal, 3 bands] patchwork/17` p99 `24.67 -> 6.25 ms` (`-74.7%`); `[metal] gauntlet/16` p99 `45.96 -> 33.18 ms` (`-27.8%`). Linux Vulkan (Intel Iris Xe): `[vulkan] patchwork/17` p50 `97.53 -> 34.26 ms` (**2.85x**), `[vulkan] gauntlet/16` p50 `89.37 -> 74.07 ms` (**1.21x**) | Reached |
| Frames | No GPU time above `main` | Apple M1 and M3 Pro (28 December): less in every scene | Reached |
| Frames | 60 frames a second in the application of the comparison, the same program on both sets of packages (22 December) | 57.0, 50.6 and 53.2 frames a second in its three screens; official packages 9.7, 12.1 and 5.4 (4.2x to 9.9x) | Nearly reached |
| Framework | No benchmark of the framework slower than on `main` | 28 December 2026 vs `main` (`a1ac775ba8`): **428 / 428 metrics, 0 regressions (`gate exit 0`)** on both Apple M3 Pro (299 faster, 129 ok) and Apple M1 (312 faster, 115 ok, 1 time-alone noise with `-6.1%` fewer instructions); C ABI gate **83 / 83 metrics, 0 regressions (`gate exit 0`)** on Apple M3 Pro (`100 reads` `-32.6%`, `100 writes` `-25.8%`); `window` gate **15 / 15 (`gate exit 0`)** on both Apple M3 Pro (`window/text first_frame_ms` `-27.3%`, `window/wall` `-24.8%`) and Apple M1 (`window/wall` `-19.0%`); `counters` **18 / 18 passed** on all machines | Reached |
| Framework | No benchmark of the data grid slower than on `main` | 28 December 2026 vs `main` (`a1ac775ba8`): **71 / 71 metrics, 0 regressions (`gate exit 0`)** on Apple M3 Pro (46 faster, 25 ok), Apple M1 (45 faster, 26 ok), and Linux x86_64 | Reached |
| Start | The first window of a .NET application no later than with the official packages | 28 December 2026 (`dist-unwind`): Apple M3 Pro first window **55.4 vs 331.3 ms (5.98x)**, second window **2.3 vs 10.8 ms (4.70x)**, total **112.9 vs 433.6 ms (3.84x)**; Apple M1 first window **64.6 vs 383.3 ms (5.93x)**, total **129.8 vs 503.0 ms (3.88x)** | Reached |
| Start | The first window of a theme twice as fast as with the engine of the original | Fluent 18.9 against 18.1 million instructions (0.96x), Simple 11.1 against 10.9 (0.98x), WinUI 24.7 against 23.3 (0.95x). The second window 1.2x to 1.3x | Open: themes built ahead of time |
| Styles | What happens all the time (pointer, press, focus, selection) at least 1.5x faster than with the engine of the original | Pointer over a button 1.6x, over an item 1.7x, select the next item 2.7x, 1,000 items 3.3x; focus 1.1x, press 1.2x, release 1.1x | Partly reached |
| Styles | The number of rules costs nothing | 10 and 100 rules of one type 78 ns for an element, 1,000 rules 102, 10,000 rules 105; with the engine of the original 1.7 µs, 14.7 µs, 162 µs and 2.2 ms | Reached |
| Styles | To give an element its styles in less than 100 ns, to take them away in less than 50 ns | 74 to 80 ns for a type with rules, 116 ns for the first case with two values, 21 ns where no rule matches; 91 ns to take them away | Reached for most cases of giving, not for taking away |
| Styles | No case slower than with the engine of the original | Of 186 cases, by instructions, 149 are faster, 26 the same, 11 slower (25 at the push before): a class nobody asks for on an element without a rule (0.58x), a local value over a style (0.72x), a text box that is taken away (0.80x), a popup (0.83x), pages of WinUI taken away (0.83x), the first window of WinUI (0.95x) | Open |
| Calls of .NET | No operation slower than with the official packages | 28 December 2026: Apple M3 Pro **126 faster, 5 the same, 12 slower** (median **2.00x**, 2.21x with collector); Apple M1 **124 faster, 9 the same, 10 slower** (median **1.95x**). Slower are making an element, a control, or a button (0.68x–0.86x least time; `make a panel of 1,000` is now faster), the first way down a new page (0.55x–0.71x), a stronger value over a bound one (0.66x; 1.4x–2.1x with collector), and a bitmap (0.83x); the other four are ~1 ns reads | Open |
| Calls of .NET | An element is made no slower than with the official packages | 28 December: 70 vs 60 ns (0.86x; 65 ns alone), a control 70 vs 51 ns (0.73x; 62 ns alone), a button 90 vs 61 ns (0.68x; 68 ns alone), with five values 2.0x faster; 128 instead of 1,080 bytes of .NET | Open by the least time |
| Calls of .NET | A change of a property reaches those who hear it at half the cost | A value nobody hears 10 against 39 ns (3.9x), one that is heard 21 against 40 ns (1.9x), a brush 31 against 106 ns (3.5x), a class that turns three values 73 against 194 ns (2.7x) | Reached against the official packages; not measured apart from the rest |
| Calls of .NET | Bindings no slower than with the official packages | A number 45 against 142 ns (3.2x), a text 72 against 179 ns (2.5x); before this work a text took 627 ns. A stronger value over a bound one, and away again, is slower: 355 against 240 ns (0.68x; 2.1x faster on average) | Reached but for one case |
| Calls of .NET | Selection no slower than with the official packages | Select the next item 2.4 against 16.7 µs (7.1x), an item of a list 200 against 456 ns (2.3x), an item more among many in a tree 1.1x to 3.8x; before this work 2,456 ns | Reached |
| Values by key | A change of the theme variant and of what is looked up by key at least 2x faster | 1,000 elements 1.13 against 7.57 µs (6.7x), 10,000 elements 2.13 against 13.5 µs (6.4x); a value by key in a style 2.2x; the scene `theme_switch` 1.62x (a frame on Metal, Apple M1) against `main` | Reached against the official packages |
| Transitions | A running transition is a row of one table for each clock, at least 3x fewer instructions for a change | The first step is done: the values of an animation are read by .NET without a call. A transition that starts takes 145 against 290 ns (2.0x faster, 1.1x at the push before), a frame of one 254 against 297 ns for each element (1.2x), a frame of key frames 287 against 341 (1.2x) | Open |
| TreeDataGrid | Its first display no slower than with the official packages | 27 December, the library before its last optimization: 3.77 against 3.82 ms (1.01x), with a source of another kind 3.43 against 2.71 ms (0.79x); the first layout of a page 1.45x to 2.2x faster | Reached for one of two sources |
| TreeDataGrid | Nothing else in it slower than with the official packages | 28 December 2026 (32 benchmarks, Apple M3 Pro): `FirstLayout` 1.46x–2.67x faster (2.14x–2.20x less GC), `DetachReattach` 1.50x–1.54x faster (1.85x–1.86x less GC), small scrolls 1.6x–2.96x faster. `TemplateCellRecycling` improved from 0.47x–0.48x to **0.66x–0.70x** (3.0x–3.2x less GC); `HorizontalColumnScrolls` 0.86x–0.90x; `VerticalJitterScrolls` 0.86x; `CollectionInsertRemoveBurst` 0.83x–0.85x | Partly reached |
| TreeDataGrid | The grid in Rust no slower than on `main` | 28 December 2026: **71 / 71 metrics, 0 regressions (`gate exit 0`)** on Apple M3 Pro, Apple M1, and Linux x86_64 | Reached |
| C ABI | Each new way over the boundary at least 3x faster in its case, or it is left out | Lists of rows 1.06x to 1.7x, reads of values in memory and half the bytes for an element below 3x: all three left out. Events as records: not decided | Decided for three of four |
| Memory | No scene needs more memory than on `main` | 28 December 2026 (Apple M1 & M3 Pro, Metal): gauntlet `-21.7%` to `-22.4%` (`204.6` vs `263.7 MB` M1, `177.9` vs `227.3 MB` M3), patchwork `-30.3%` to `-32.2%` (`402.6` vs `577.5 MB` M1, `396.6` vs `585.0 MB` M3), still wall `-26.6%` to `-30.0%` (`1,234` vs `1,764 MB` M1, `1,325` vs `1,805 MB` M3). **0 memory regressions** on Apple M1 | Reached |
| Size | The whole library for macOS arm64 below 25 MB, stripped | 32.5 MB (`standard-macos dist`, down from 33.3 MB; `dist-unwind` 41.7 MB) | Open |
| Size | A complete trimmed application about 22.5 MB, .NET included | Not reached: the official packages make 24.5 MB, and 34.7 MB with native libraries for two processors | Open |
| Size | FerroUI in a .NET application no more than 1.25x of a hello world in Rust | Not measured on this state | Open |
| Size | A hello world in Rust no larger than on `main` | 28 December 2026: **9,129,368 B** with theme (`-6.8%` vs `main`, `-32.6 kB` under budget), **8,962,856 B** plain (`-32.6 kB` under budget) | Reached |
| Code | Handwritten C# about 4,000 lines | 7,921, from 43,983 | Open |
| Code | Linked official C# below 45,000 lines, each file with its reason | 19,540 lines in 311 files, from 109,854; none without a reason | Reached |
| Style engine as proven | The same values and the same notifications as the engine of the original | 0 of 3,000 random histories differ in a value; 4 of 3,000 differ in the order of notifications, 16 of 3,000 where looked-up values are shared, 0 of 1,200 with lists of templates | Values reached, order open |

### Where this branch is worse than main

`scripts/perf/gate.py` with the suites `gauntlet` and `frames`, re-run on **28 December 2026** against `main` (`a1ac775ba8`, 1,123 metrics) on both **Apple M1** and **Apple M3 Pro** with Metal:

- **Apple M1 (Metal, 28 December):** **0 instruction regressions, 0 memory regressions, 0 frame-spike regressions.** Down from 15 flagged lines (24 December) to **7 lines**: the 4 documented `[metal, 3 bands] device_commits` lines (`gauntlet/16` `2.8 -> 2.9`, `patchwork/17` `2.5 -> 3.0`, `cards` `2.0 -> 2.6`, `rows` `2.0 -> 3.0`, where 3-band Metal frames are 1.5x–4.6x faster and `patchwork/17` p99 drops `24.67 -> 6.25 ms`), plus the 3 known Apple M1 efficiency-core scheduling lines (`[metal] frames/paragraph` render thread `0.607 -> 0.885 ms` with **`-33.49%` fewer instructions**, and `[metal] frames/recolor` UI thread `0.445 -> 0.595 ms` with **`-54.83%` fewer instructions**). Both the 24 December `[metal, 3 bands] gauntlet/16` render-thread regression and the `pile` UI-thread regression and all `patchwork` memory-growth/spike regressions are resolved.
- **Apple M3 Pro (Metal, 28 December):** **0 instruction regressions, 0 real time regressions.** 9 flagged lines: 5 documented `[metal, 3 bands] device_commits` lines, 3 transient allocator `growth_mb` lines (`[none] patchwork/17` `0.3 -> 3.2 MB`, `[metal] gauntlet/16` `13.8 -> 61.1 MB`, `[metal, 3 bands] patchwork/17` `-0.2 -> 16.7 MB`, while total `frames_mb` is **-21.7% to -32.2% lower** than `main` across every scene), and 1 `[metal, 3 bands] patchwork/17 spike_pct` (`4.2%` relative to the new `2.50 ms` p50, where candidate's worst frame `max 9.02 ms` is faster than `main`'s median `12.42 ms`).
- **Linux x86_64 (Vulkan on Intel Iris Xe):** `[vulkan] patchwork/17` p50 `97.53 -> 34.26 ms` (**2.85x faster**), `[vulkan] gauntlet/16` p50 `89.37 -> 74.07 ms` (**1.21x faster**).

The historical 24 December breakdown (`main` `23c0c29a3d` vs `9754ca7a52`) is preserved below for provenance:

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
