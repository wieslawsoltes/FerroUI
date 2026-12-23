# Performance review

Where time goes from a call of .NET through the C ABI into the engine, layout and drawing, what is
slower than it should be, and the order in which it is changed. The comparison was measured on
22 December 2026 on an Apple M3 Pro, FerroUI.DotNet against the official packages 12.2.2. The steps
that led here are under [Done](#done), each with its own figures.

How to repeat it: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> compare`
runs the same program on both sets of packages in turns and adds the calls and the memory of each
operation. A factor says how many times as fast something is: 2x takes half the time, 0.5x twice the
time. What limits whole applications is in [performance-map.md](performance-map.md), the style
engine alone in [style-engine.md](style-engine.md), how the two sides share their state in
[dotnet-architecture.md](dotnet-architecture.md).

## Result

Of 63 operations 50 are faster than with the official packages, 9 the same, 4 slower. On 21 December, before
this review, 25 of 62 were slower, the worst of them five times: selecting an item of a list took 2,456 ns
instead of 453, a text by a binding 627 instead of 168.

The table has the least time of three turns of both programs, the slowest factor first. Times are for one thing (an
element, a value, an item) of a thousand; a page, a window and a popup are one thing. The machine did other work
beside it, which both programs met in turns.

| Operation | Ours | Official | Factor | Calls into FerroUI | Bytes of .NET | Official |
|---|---:|---:|---|---:|---:|---:|
| make an element | 72 ns | 55 ns | 0.76x, slower | 0 | 144 | 1,080 |
| read the bounds | 2 ns | 2 ns | 0.77x, slower | 0 | 0 | 0 |
| a brush that is a resource, replaced | 6 ns | 5 ns | 0.84x, slower | 0 | 0 | 0 |
| a brush from the variant, at another one | 381 ns | 344 ns | 0.9x, slower | 0 | 0 | 122 |
| set a brush | 111 ns | 113 ns | 1.0x, the same | 1 | 0 | 80 |
| read a value that is set | 4 ns | 4 ns | 1.0x, the same | 0 | 0 | 0 |
| a class that turns three values on or off | 206 ns | 202 ns | 1.0x, the same | 1 | 0 | 241 |
| a binding to a text, updated | 176 ns | 174 ns | 1.0x, the same | 1 | 56 | 176 |
| show a window and close it | 65,608 ns | 63,369 ns | 1.0x, the same | 50.1 | 4,304 | 123,706 |
| class: removed | 204 ns | 196 ns | 1.0x, the same | 1 | 0 | 240 |
| style: added to the window | 637 ns | 641 ns | 1.0x, the same | 0 | 0 | 569 |
| style: removed from the window | 389 ns | 387 ns | 1.0x, the same | 0 | 0 | 432 |
| value: by a dynamic resource | 1,667 ns | 1,700 ns | 1.0x, the same | 0 | 8 | 3,857 |
| lay out after all changed | 293 ns | 327 ns | 1.1x faster | 0 | 0 | 312 |
| value: by a binding | 1,917 ns | 2,081 ns | 1.1x faster | 0 | 1,057 | 4,297 |
| class: added | 214 ns | 251 ns | 1.2x faster | 1 | 0 | 504 |
| value: by a template | 2,791 ns | 3,366 ns | 1.2x faster | 0 | 240 | 7,858 |
| attach an element a style gives a brush, and take it away | 1,489 ns | 1,934 ns | 1.3x faster | 2 | 120 | 4,163 |
| value: by a brush | 1,112 ns | 1,421 ns | 1.3x faster | 0 | 8 | 3,297 |
| local: cleared | 46 ns | 58 ns | 1.3x faster | 1 | 0 | 80 |
| find a resource of the window from an element | 41 ns | 57 ns | 1.4x faster | 0.1 | 0 | 0 |
| attach: Border | 755 ns | 1,032 ns | 1.4x faster | 0 | 9 | 2,916 |
| value: by two numbers | 1,086 ns | 1,513 ns | 1.4x faster | 0 | 8 | 3,465 |
| set a value a listener hears | 29 ns | 43 ns | 1.5x faster | 0 | 80 | 80 |
| attach an element a style gives two values, and take it away | 1,296 ns | 1,974 ns | 1.5x faster | 2 | 120 | 4,411 |
| focus: the next text box | 20,667 ns | 30,328 ns | 1.5x faster | 5 | 256 | 54,264 |
| enable: a panel of 1000 | 4,656 ns | 6,855 ns | 1.5x faster | 1 | 64 | 2,600 |
| attach an element, and take it away | 966 ns | 1,576 ns | 1.6x faster | 2 | 120 | 3,915 |
| lay out after one of a hundred changed | 82 ns | 131 ns | 1.6x faster | 0 | 0 | 130 |
| disable: a panel of 1000 | 4,716 ns | 7,512 ns | 1.6x faster | 1 | 64 | 3,460 |
| read a value that is inherited | 3 ns | 5 ns | 1.7x faster | 0 | 0 | 0 |
| detach: TextBlock | 537 ns | 917 ns | 1.7x faster | 0 | 17 | 827 |
| set the same value | 4 ns | 8 ns | 1.8x faster | 0 | 0 | 0 |
| detach: Border | 355 ns | 652 ns | 1.8x faster | 0 | 17 | 826 |
| local: a value over a style | 23 ns | 42 ns | 1.8x faster | 1 | 0 | 80 |
| select an item of a list | 245 ns | 475 ns | 1.9x faster | 1 | 0 | 1,504 |
| attach: Button | 14,753 ns | 27,305 ns | 1.9x faster | 0 | 9 | 46,098 |
| read a value that is not set | 2 ns | 5 ns | 2.0x faster | 0 | 0 | 0 |
| attach: Slider | 111,257 ns | 227,663 ns | 2.0x faster | 0 | 9 | 189,053 |
| recycle: a page of a list | 13,595 ns | 27,070 ns | 2.0x faster | 16.1 | 297 | 29,175 |
| make an element with five values | 162 ns | 337 ns | 2.1x faster | 1 | 144 | 2,256 |
| attach: ComboBox | 121,727 ns | 252,029 ns | 2.1x faster | 7 | 233 | 216,844 |
| pointer: over a button | 16,595 ns | 36,208 ns | 2.2x faster | 9 | 201 | 9,336 |
| inherit a value | 13 ns | 33 ns | 2.5x faster | 0 | 0 | 0 |
| attach: TextBox | 147,497 ns | 366,177 ns | 2.5x faster | 0 | 9 | 264,039 |
| a binding to a number, updated | 53 ns | 140 ns | 2.6x faster | 0 | 80 | 200 |
| detach: TextBox | 16,865 ns | 44,019 ns | 2.6x faster | 0 | 17 | 18,018 |
| detach: Slider | 12,122 ns | 32,215 ns | 2.7x faster | 0 | 17 | 13,987 |
| bring an item of a list into view | 106,489 ns | 293,589 ns | 2.8x faster | 123 | 2,112 | 256,810 |
| detach: a page of 1,000 | 3,570 ns | 10,331 ns | 2.9x faster | 0 | 16 | 4,191 |
| attach: a page of 1,000 | 27,219 ns | 90,096 ns | 3.3x faster | 0 | 8 | 56,751 |
| attach: CheckBox | 38,789 ns | 137,942 ns | 3.6x faster | 0 | 9 | 126,756 |
| detach: CheckBox | 4,325 ns | 16,119 ns | 3.7x faster | 0 | 17 | 7,995 |
| detach: Button | 1,688 ns | 6,432 ns | 3.8x faster | 0 | 17 | 4,282 |
| detach: ComboBox | 10,205 ns | 39,649 ns | 3.9x faster | 5 | 97 | 15,491 |
| set a value nobody hears | 10 ns | 42 ns | 4.3x faster | 0 | 0 | 80 |
| set an enumeration | 9 ns | 40 ns | 4.3x faster | 0 | 0 | 64 |
| pointer: press and release a button | 141,492 ns | 805,063 ns | 5.7x faster | 16 | 272 | 125,193 |
| variant: light to dark, 10,000 | 3,203 ns | 20,065 ns | 6.3x faster | 0 | 0 | 8,659 |
| select: the next item | 3,480 ns | 24,941 ns | 7.2x faster | 8 | 80 | 21,192 |
| a window of 100,000 elements appears | 2,398 ns | 18,625 ns | 7.8x faster | 3.5 | 293 | 10,740 |
| variant: light to dark, 1,000 | 1,677 ns | 14,229 ns | 8.5x faster | 0 | 0 | 8,424 |
| attach: TextBlock | 1,155 ns | 10,054 ns | 8.7x faster | 0 | 9 | 12,228 |

What is still slower: an element, whose object in .NET is made with its weak handle and its record in FerroUI. The first
values make up for it (with five values 2.1x faster). The next two differ by a nanosecond or less, the last one by a
tenth.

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
| the program begins | 19.8 | 26.0 | 0.76x | 21.1 | 25.0 | 0.84x |
| the application is set up, from there | 52.4 | 51.0 | 1.03x | 20.8 | 27.2 | 0.76x |
| the first window is shown and closed, from there | 344.7 | 75.3 | 4.58x | 119.9 | 35.5 | 3.38x |
| a second window is shown and closed, from there | 11.7 | 3.8 | 3.08x | 7.5 | 3.6 | 2.08x |
| all of it | 425.6 | 155.8 | 2.73x | 168.1 | 91.2 | 1.84x |

*Compiled ahead* is what an application gets with `PublishReadyToRun`: the assemblies have machine code beside their own,
which `ahead.sh` makes for the measurement, of all assemblies of both programs. Compiling them together gives no more than
each for itself. Two parts are slower than the official ones. The time before the program begins is the host of .NET, which
looks at each assembly beside the program: this one has 36, as it refers to every package, and the other one 19. What the
setting up takes is open.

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
