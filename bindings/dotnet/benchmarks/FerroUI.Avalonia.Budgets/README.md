# Counts, Lives and Times of FerroUI.DotNet

One program, and a few questions. `run.sh` builds it and gives it the library of FerroUI to use.

| Command | Question | Fails when |
| --- | --- | --- |
| `run.sh <library> budgets` | How often does an operation cross between .NET and FerroUI, and how much memory of .NET does it take, for each thing it is done to? Does each thing take more of the processor when there are four times as many? | It is more than `budgets.json` allows. Less is printed, and the budget is lowered with `--write`. Also when each of 4,000 things takes more than 1.3 times the instructions of each of 1,000. |
| `run.sh <library> lives` | Is everything given back after the histories that went wrong once, and what does an element do that is used too late, by a finalizer or by another thread? | An object lives, or a count of what is alive is higher after one more round. |
| `run.sh <library> aot` | The same lives in a program compiled ahead (Native AOT). | As `lives`. |
| `run.sh <library> micro` | How long does an operation take? | Never: times are for judging. `--write` keeps them in `micro.json`, and the next run says for each line whether the difference is more than the noise. |
| `run.sh <library> compare` | How many times as fast as with the official packages is every operation (`Operations.cs`), are styles in an application with a theme (`Styles.cs`), are the ways through the trees (`Walks.cs`), are text, bitmaps, drawing and animations (`Media.cs`), and is what somebody does with an application (`Uses.cs`)? | Never. The counts of the same cases are in `budgets.json`, and `budgets` fails when one grows. |
| `run.sh <library> threads` | What does a question about an element answer on another thread than that of the interface with the official packages, and which answer otherwise here (`Threads.cs`)? | Never. |
| `run.sh <library> start` | How long does the first window take, beside the official packages? Each turn is a process of its own; nothing is drawn. | Never. |
| `run.sh <library> starts <library>...` | How long does the first window take with this library and with others, drawn, with the font of the system and with Inter? The name of a library is that of its folder. | Never. |
| `run.sh <library> parts [--drawn]` | Where does the time of the first window go: for each step its time, the methods .NET compiles in it with their time, and what it allocates and the pages of memory it touches, beside the same step of a second window? | Never. |
| `dotnet run -c Release --project Hears compiled <folder>` | Which methods does .NET compile until the first window was shown? A file for each assembly, which `crossgen2 --partial --mibc` takes: machine code for these methods and no others. | Never. |
| `dotnet run -c Release --project Hears types` | Which types does .NET load until the first window was shown, and how long does that take? | Never. |

- `--only <text>` takes the operations or histories with the text in their names; an operation is the one of just that name where the text ends with `$`, and `|` stands between several. `budgets --detail` names the functions that were called.
- The counts are exact and the same in every run: `tools/counting` builds a library that has the same functions as that of FerroUI, adds one to a counter and jumps on.
  A normal library has no counter and pays nothing. Functions of .NET that FerroUI gets as an argument of a call (a job, a timer) are not counted yet.
- Crossings and bytes are counted after warm rounds: what is done once for a class or for the process is no part of them.
- An operation is declared once, in `Operations.cs`, `Styles.cs`, `Walks.cs`, `Uses.cs` or `Media.cs`, for the counts and for the times.
- `compare` times both in turns, three times each, and compares the fastest rounds: `2.1x faster` is less than half the time. The cases that are slower are listed again at the end.
  `Official/` is the same program with the packages of nuget.org (`-p:OfficialVersion`); it needs no library of FerroUI.
- `compare` times an operation that changes what all later ones take (`Operation.IsAlone`) in processes of its own (`sample --alone`): after a window of 100,000 elements every frame of the official packages takes about 0.2 ms more, with nothing of that window left.
- With `--drawn` the renderer is Skia, and the operations are those that need pixels (`Operation.IsDrawn`): the one of the headless platform makes a bitmap
  that has a size and none, in the official packages too. `compare` does them in processes of their own, with `Drawn/` for the official packages.
- `start` times `Ours/` and `Official/`: the same files and the same constants, with the packages of the same names of each. `Hears/` asks what that start has .NET do.
- What a case has to do before each round, as making the controls that are attached, is neither counted nor timed (`Case.Before`).
- Beside the times are the instructions the thread of the interface ran for each thing, where the system counts them (macOS on Apple silicon): the fewest of
  a round, and those of all rounds together, which have the collections and what is given back after them. A time has a noise of some percent, and the count has
  none to speak of: two times that differ with the same instructions are of the memory or of what else the machine did.
- `--size <n>` does each operation to so many things instead of 1,000. A hundred lie in the nearest memory of the processor with all that belongs to them.
- An operation that is about a value looks once whether the value comes (`Painted`): where it does not, the time is that of something else.
