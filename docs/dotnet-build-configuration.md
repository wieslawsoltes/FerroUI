# Build configuration of FerroUI.DotNet

How to build an application on the FerroUI.DotNet packages so that it is small, starts fast, or both, and how to build the
native library yourself. The first part is for somebody who builds an application, the second for somebody who builds the library.

Every number here is measured and says of what. **Not measured yet** marks a number that is missing, **not built yet** a mechanism
that does not exist or does not work today: neither is a promise. Sizes are in MB of 1,000,000 bytes, of files as they ship.

## 1. What do you ship, and what to set

| You ship | Set | Native library | Published folder | Start until the first window was shown and closed |
|---|---|---|---:|---:|
| [A desktop application](#11-a-desktop-application) | `PublishReadyToRun`, a runtime identifier | full | not measured yet | 91.2 ms (official packages: 168.1 ms) |
| [A small download, or a fast first start](#12-a-small-download) | `PublishAot` with the archive of the library | in the program | 22.4 to 27.1 MB (official packages: 24.3 to 25.7 MB) | another measurement: [there](#trimming-the-native-side) |
| [The fastest start](#13-the-fastest-start) | `PublishReadyToRun` | any | not measured yet | 91.2 ms (155.8 ms without) |
| [A server without a screen](#14-a-server-without-a-screen) | the package `Headless` and its flavor | `Headless` | not measured yet | not measured yet |
| [iOS, Android, browser](#15-ios-android-and-the-browser) | the package of the platform | full, or the flavor of the platform | not measured yet | not measured yet |

The start is that of a page of common controls without a screen, the middle of ten turns on macOS arm64, all parts of it in
[performance-review.md](performance-review.md). The same program with the official packages takes 425.6 ms, and 168.1 ms compiled ahead.

A build for debugging (`dotnet run`) needs none of this.

### 1.1 A desktop application

```xml
<PropertyGroup>
  <TargetFramework>net11.0</TargetFramework>
  <OutputType>WinExe</OutputType>
  <PublishReadyToRun>true</PublishReadyToRun>
</PropertyGroup>
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet.Desktop" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Themes.Fluent" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

```bash
dotnet publish -c Release -r osx-arm64    # or osx-x64, linux-x64, linux-arm64, win-x64, win-arm64
```

With `-r` the folder has the native library of that platform only. A portable publish, without `-r`, has one for each platform that
was restored; `FerroUINativeRids` keeps those you name:

```xml
<FerroUINativeRids>linux-x64;win-x64</FerroUINativeRids>
```

An application that uses SkiaSharp as well gets a second native library with Skia in it, although the full flavor has it already.
`<FerroUIPruneStandaloneSkiaNative>true</FerroUIPruneStandaloneSkiaNative>` leaves the second one out (3.97 MB on `linux-x64`).

### 1.2 A small download

```xml
<PropertyGroup>
  <PublishTrimmed>true</PublishTrimmed>
  <SelfContained>true</SelfContained>
</PropertyGroup>
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Themes.Fluent" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native.Vello.linux-x64" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

- The flavor decides more than anything else on the native side: [2.3](#23-features-and-flavors) has the bytes of each.
- `FerroUI.DotNet.Fonts.Inter` is six font files, 1.88 MB. An application with the fonts of the system or its own needs neither the package nor
  `WithInterFont()`.
- `PublishTrimmed` drops managed code, and the native library stays as its package has it. With `PublishAot` the native side can follow what is
  left: [Trimming the native side](#trimming-the-native-side).

#### Trimming the native side

`PublishAot` has two forms: with the native library in the program, and with the library as the package has it beside the program. Which one an application needs:

| What counts | Form |
|---|---|
| The size of the download, or the first start after an installation or an update | in the program |
| Repeated starts alone | either one: the difference is within what the machine does |
| Classes that are not named in the code, as in documents that are loaded while the program runs ([1.6](#16-documents-axaml)) | beside it: in the program are the classes the application names |
| Several programs in one folder that share the library | beside it |
| A replaced or a separately signed native library | beside it |

Three applications of `bindings/dotnet/samples`, published by `scripts/dotnet_published.py` (macOS arm64, 25 December 2026): `HelloWorld`, a text and a button;
`Contacts`, as most applications are, with a menu, a list with a template, fields, pictures, a dialog and bindings; and `EveryControl`, one of each control.

**Size**, all files of the folder without symbols, each stripped, the official packages without their parts for the other processor:

| Application | Library in the program | Library beside it | Official packages | In the program, against official | Beside it, against official |
|---|---:|---:|---:|---:|---:|
| `HelloWorld` | 22,376,432 | 38,479,776 | 24,260,272 | 0.92x | 1.59x |
| `Contacts` | 24,691,104 | 39,947,440 | 24,424,816 | 1.01x | 1.64x |
| `EveryControl` | 27,055,056 | 38,825,856 | 25,679,248 | 1.05x | 1.51x |

**First start:** from the start of the process to the first frame of the open window, of a copy the system has not checked yet, as after an installation, though its files are in
memory. The middle of five, and the shortest and longest:

| Application | Library in the program | Library beside it | Official packages | In the program, against official | Beside it, against official |
|---|---:|---:|---:|---:|---:|
| `HelloWorld` | 494 ms (469 to 594) | 737 ms (685 to 887) | 1,064 ms (997 to 1,433) | 0.46x | 0.69x |
| `Contacts` | 531 ms (468 to 610) | 829 ms (718 to 1,143) | 1,063 ms (1,060 to 1,776) | 0.50x | 0.78x |
| `EveryControl` | 567 ms (531 to 603) | 791 ms (730 to 1,077) | 1,139 ms (1,056 to 1,622) | 0.50x | 0.69x |

**Repeated start** of one folder, the middle of fifteen turns in which another form begins each time, and the instructions of the process until that frame:

| Application | Library in the program | Library beside it | Official packages | Instructions, in millions: in the program, beside it, official |
|---|---:|---:|---:|---:|
| `HelloWorld` | 183 ms (164 to 214) | 210 ms (159 to 252) | 223 ms (184 to 255) | 912, 935, 846 |
| `Contacts` | 208 ms (167 to 238) | 223 ms (175 to 268) | 242 ms (202 to 291) | 1,035, 1,053, 974 |
| `EveryControl` | 241 ms (192 to 289) | 253 ms (188 to 299) | 291 ms (246 to 342) | 1,150, 1,158, 1,273 |

The machine did other work too.

- **First start:** the form with the library in the program needs 28 to 36 % less time than the one with the library beside it, and its slowest start was faster than the fastest
  of the other. The process itself does 4 to 8 % more in a first start than in a repeated one, in every form; the rest of the time goes by
  outside it, probably in the check of the files by the system.
- **Repeated start:** the times alone do not decide between the two. The one with the library in the program was ahead in 10, 10 and 8 of the fifteen turns, with 1 to 2 % fewer
  instructions and 8 to 11 % fewer page faults.
- **Against the official packages** both forms show the frame earlier. With the library in the program `HelloWorld` and `Contacts` need 8 and 6 % more instructions until then, and
  `EveryControl` 10 % fewer.

`--starts 15` of the script measures the times again.

```xml
<PublishAot>true</PublishAot>
<RuntimeIdentifier>osx-arm64</RuntimeIdentifier>
```

| | The native library | What is left out of it |
|---|---|---|
| `PublishAot`, and the package brings the archive | in the file of the application | the window systems, renderers, themes and classes the application does not name |
| `PublishAot` without the archive | a file beside the application | nothing |
| `PublishTrimmed` alone | a file beside the application | nothing: there is no linker on that way |

The archive is `static/<rid>/libferroui_avalonia.a` in the native package of the platform, on Windows `ferroui_avalonia.lib`. Nothing else is set: the build finds
it, the C# then calls the functions themselves, and the linker drops those nothing calls. How it works is in [binary-size.md](binary-size.md), section 4.43.

- **A recording ([2.6](#26-a-recording-of-what-runs)) makes this form larger**, not smaller: `HelloWorld` had 22,803,296 bytes with one and 22,245,184 without, from the same
  source. The linker has left out what does not run already, and what is left is made faster and larger. Do not use one for the size of a linked application.
- **The packages have no archive unless they are packed with it:** `--include-static` of `scripts/native_build.py`, `FERRO_INCLUDE_STATIC_LIB=1` for
  `scripts/pack_dotnet_packages.sh`, `include_static` in the workflow of the packages.
- `FerroUIStaticLibrary` names an archive in another place, as one of your own build.
- `TypeMapEntryAssembly` belongs to these packages here: the compiler begins there to look for the classes in use. The build warns when it is set to
  something else.
- A document without a compiled form cannot be loaded in such a program ([1.6](#16-documents-axaml)).
- The packages name the frameworks and libraries of the system the archive needs, and have the linker keep one copy of equal functions and leave out the table
  of function starts. Without that table a tool that looks at the program without its symbols guesses where a function begins; the symbols beside it have it.

To see what keeps something in the managed part, let the compiler write what it kept and why. The files are in the folder `native` under `obj`:

```xml
<IlcGenerateMapFile>true</IlcGenerateMapFile>
<IlcGenerateDgmlFile>true</IlcGenerateDgmlFile>
```

### 1.3 The fastest start

```xml
<PublishReadyToRun>true</PublishReadyToRun>
```

The assemblies have machine code beside their own, and start 1.7 times faster (155.8 to 91.2 ms, above). An assembly compiled for itself has no
code for a generic class of another one with its own types: the property of an enumeration of `Avalonia.Controls` is a class of `Avalonia.Base`
with a type of `Avalonia.Controls`, and .NET compiles its methods at every start, some 500 until the first window is there. So the packages tell
the compiler that their assemblies come together (`--inputbubble`, `--compilebubblegenerics`), and the application gets such code for its own types as well; the time that
saves is **not measured yet**. The published assemblies then belong to each other: `FerroUICompilesAsOne` = `false` leaves it out, for somebody who
replaces a single one of them in a published folder. `PublishReadyToRunComposite` makes one file of all of them and gives no more in the same
measurement; without `SelfContained` the SDK ignores it.

`PublishAot` compiles the whole application ahead of time, without assemblies beside it. The comparison application of [performance-review.md](performance-review.md) is
published this way and runs. An override of `OnPropertyChanged` is found there, too: the sample `Contacts` has one. How fast three applications start in each of its forms is in
[Trimming the native side](#trimming-the-native-side).

What the comparison application ships with `PublishAot`, `osx-arm64`, 20 December 2026, all files of the folder:

| File | FerroUI.DotNet | Official packages |
|---|---:|---:|
| The application | 9.92 MB | 18.68 MB |
| The library of the framework | 63.22 MB (`dist-unwind`, full flavor) | 1.53 MB |
| Skia | in the library, and 4.50 MB a second time | 15.20 MB, for two processor types |
| HarfBuzz | in the library | 2.92 MB, for two processor types |
| **All** | **77.64 MB** | **38.33 MB** |

`FerroUIPruneStandaloneSkiaNative` leaves the second Skia out.

What leaves out the controls no line uses is the form with the library in the program, with the sizes of three applications:
[Trimming the native side](#trimming-the-native-side). With `PublishTrimmed` and a .NET of its own `HelloWorld` has 50,253,273 bytes (a library that is 0.2 MB smaller), and
31,307,079 with the official packages.

### 1.4 A server without a screen

```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet.Headless" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native" Version="12.2.1-ferroui.1" ExcludeAssets="all" />
  <PackageReference Include="FerroUI.DotNet.Native.Headless.linux-x64" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

For tests, pictures of pages and containers: no window system, no Skia, no system library of a desktop. It draws with the processor,
as there is no GPU to draw with.

### 1.5 iOS, Android and the browser

| Platform | Package | What it links |
|---|---|---|
| iOS | `FerroUI.DotNet.iOS` | a static library: the linker of the application drops what nothing reaches |
| Android | `FerroUI.DotNet.Android` | a shared library for each ABI; `RuntimeIdentifiers` decides which |
| Browser | `FerroUI.DotNet.Browser` | a static library, linked by Emscripten into the module of the application |

For Android ship one ABI for each package (`android-arm64` for devices); both in one package double its native part.

### 1.6 Documents (`.axaml`)

The documents and the `AvaloniaResource` items of a project are in its assembly under the addresses of the official packages,
`avares://<assembly>/<folder>/<file>`. There are two ways to use a document:

| | When | What the program has |
|---|---|---|
| Compiled | A package brings the build tasks of the official ones (`AvaloniaBuildTasksLocation`) and `EnableAvaloniaXamlCompilation` is `true` | code of each document, no loader |
| Loaded | otherwise | the text of each document, and the loader of FerroUI |

No registration is needed for the second: `AvaloniaXamlLoader.Load(this)`, `AvaloniaXamlLoader.Load(uri)` and the includes look for
the loader at the first document without a compiled form. The document of a class is read once, and sets up each object of it.

The loader is 2.9 MB of the native library in a program that has the library linked in. A program with `PublishTrimmed` or
`PublishAot` leaves it out when none of its own documents needs it. `FerroUILoadsMarkup` decides otherwise:

```xml
<!-- A library or a folder has documents this project does not know of. -->
<FerroUILoadsMarkup>true</FerroUILoadsMarkup>
```

- With `false`, a document without a compiled form ends in the `XamlLoadException` the official packages throw for it.
- The loader finds the classes a document names by their names. `PublishTrimmed` drops a class that only a document names: name its
  assembly in a `TrimmerRootAssembly` item.
- `PublishAot` leaves no metadata, so nothing can be loaded there: the build warns of documents without a compiled form, and loading
  one throws an `XamlLoadException` that says so.

## 2. Building the native library

A machine needs what [development-environment.md](development-environment.md) lists for macOS, Linux, Windows and WSL. What the
packages have, which platform gets which flavor, and how they are packed is in
[dotnet-native-packaging.md](dotnet-native-packaging.md).

```bash
python3 scripts/native_build.py build --rid host --crate dotnet --flavor full --out stage
python3 scripts/native_build.py verify --stage stage
```

The same command builds for every platform: `--rid` names it, and `--profile` takes the place of the profile of the packages. It sets
six things a plain `cargo build` does not:

- `FERROUI_CAPI_FUNCTIONS`: of the C ABI only the functions this library names are compiled.
- the linker `scripts/dotnet_linker.py`: only the functions the C# imports by name are exported, 294 with those of the tests, so that the linker drops
  what nothing reaches. The others the C# calls are in a table of addresses. On Windows rustc starts it through
  `scripts/dotnet_linker.bat`; no library has been built there with it yet.
- the version of macOS: the same script links the library for macOS 13.3, where a program in Rust is for 11.0. The C++ parts, Skia first of all, call one function
  the system has since 13.3 when they are built with a newer Xcode (`std::__libcpp_verbose_abort`); everything else the library calls is older, by the headers of
  the system: `libcompression` for the packed shaders is there from macOS 10.11 and iOS 9.0. The run time of .NET 11 needs 14.0, so no application is kept from a
  system by it. (`net11.0-macos12.0` in the packages names the SDK an application is built with, not where it runs.) From 12.0 on the linker writes
  chained fixups in place of the older relocations, which are smaller. The pointers in the constants are changed while the library is loaded with
  either form: the system does it page by page only for the images a program starts with, and .NET loads the library later. What shortens the
  load is fewer pages with pointers in them: the profile `dist` has half as many of them as `fast-release` (3.2 and 5.9 MB). The effect on the
  start is **not measured yet**. Do not set `MACOSX_DEPLOYMENT_TARGET` for this:
  it applies to every crate and has Skia built again. The C and C++ parts are compiled for the system of the machine that builds, as no lowest version is set
  for them; no check of the version in them asks for more than macOS 13, so none is decided wrongly where .NET 11 runs.
- the frameworks of macOS: the library names only those it calls (`-dead_strip_dylibs`, the same script), as each is loaded with it.
- the flags that strip the library without breaking its layout.
- `--crate-type cdylib` as an option of Cargo. In a build of your own put it before the `--`: after it, Cargo goes by the manifest, which names
  an `rlib` too, and leaves link-time optimization out without a word. With `FERROUI_WHOLE_PROGRAM=1`, which the script sets, the linker refuses
  such a library.

### 2.1 Profiles

| Profile | For | Link-time optimization | Panic | Symbols |
|---|---|---|---|---|
| `fast-release` | working on the library | none | unwinds | stripped by the build tool |
| `release` | programs in Rust with names in a backtrace | thin, 16 units | ends the process | kept |
| `release-unwind` | `release` for a host that catches panics | thin, 16 units | unwinds | kept |
| `dist` | what ships: programs in Rust, the packages | fat, 1 unit | ends the process | stripped |
| `dist-unwind` | `dist` for a host that catches panics | fat, 1 unit | unwinds | stripped |
| `browser-unwind` | the browser: the link of a module for .NET needs exceptions | thin, 1 unit | unwinds | kept |

The library, macOS arm64. Those of December 19 to 22 were built **without the link-time optimization of their profile**, which Cargo had left out
([binary-size.md](binary-size.md), section 3.8):

| Profile | Features | Library | State |
|---|---|---:|---|
| `dist` | `standard` | 32.10 MB | 25 December 2026, with link-time optimization, signed as the packages are |
| `dist` | `standard` | 36.22 MB | 22 December 2026, evening |
| `fast-release` | `full` | 93.04 MB | 22 December 2026 |
| `dist-unwind` | `full` | 72.11 MB | 22 December 2026, the same source |
| `dist-unwind` | `full` | 63.22 MB | 20 December 2026, with fewer features and a smaller binding |
| `release-unwind` | `full` | 82.23 MB | 19 December 2026, with fewer features and a smaller binding |

The four of `full` have every function of the C ABI they contain among their exports, `standard` only those the C# imports. `full` with `dist` is
**not measured yet**. What the 36.22 and the 72.11 MB consist of is in [binary-size.md](binary-size.md), section 3.8.

### 2.2 Abort or unwinding

The packages ship a library that ends the program at a panic (`dist`), on all systems but the browser. It needs no tables for unwinding, which
were 12.1 of the 72.11 MB, and no code that cleans up on the way. **State:** the library is built and measured on macOS arm64. The suites have
not been run with it yet, and one case is open (below). What this section says otherwise follows from the code and the platforms.

**What an application causes is a result in both.** A wrong argument, a null, an index out of range, a second parent, a value of another
type, a handle of an object that is gone, a call from another thread, an operation the state refuses: the function returns a status with its
text, and .NET throws the exception that belongs to it (`InvalidOperationException`, `ArgumentException`, `NotSupportedException`). An
exception of .NET in a handler, an override, a converter, a template or a job does not pass through FerroUI: it is kept, FerroUI finishes its
work, and the call that was around the code throws it again with its own stack trace. What nobody called for goes to
`Dispatcher.UnhandledException`. None of this needs unwinding ([3.9 of the architecture](dotnet-architecture.md)).

**What is left is a fault of FerroUI itself**, a broken rule between its own parts:

| | Unwinding | Abort |
| --- | --- | --- |
| The program | goes on, with an object that may be half changed | ends |
| What tells of it | an exception in .NET with the text of the panic (`FERRO_PANIC`) | standard error has the thread, the place in the source and the text; the crash report of the system has the signal (`SIGABRT`, on Windows a fail-fast exception) and the native stack, which the symbols name (2.4) |
| `AppDomain.UnhandledException` | as for any exception nobody handles | not raised, as for any other end of a process by native code |

A panic on a thread of FerroUI, the one that renders or one that decodes an image, ends the program too; in a library that unwinds it is
written to the log and the next frame or image goes on. An overflow of the stack and memory that runs out end the program in both. A designer
that runs the application in a process of its own loses that process, not itself.

**Open.** What asks for a part of the platform before `AppBuilder` has set one up (a window, a cursor, a bitmap) is still a panic in
`FerroLocator` and ends the program. With the original it is an `InvalidOperationException`, and it has to be one here before this library ships.

To see whether an application meets a fault, run its tests with a library that unwinds (`dist-unwind` or `fast-release`): each panic writes
`panicked at` with its place to standard error, and each of them would end the program with the library that ships.

**Native code against the C ABI.** A function that returns `FerroStatus` returns `FERRO_OK` or a negative status, and `ferro_last_error` has
the text of the last failure on the same thread until the next one; a call that succeeds leaves it as it is, so look at the status first
([c-abi.md](c-abi.md), section 5). A callback FerroUI calls returns the same and never throws, unwinds or jumps
(`longjmp`) through FerroUI, in both forms: a panic of Rust or an exception of C++ is caught in the callback and returned as a status. A
library in Rust that links the C ABI as a crate has the panic strategy of the program that links it.

**To choose**, for a library of your own: abort for an application, where a fault of the library should end the program with a report; unwinding
for a tool that runs code it does not trust and has to survive a fault of the library, as a designer or a previewer does.

### 2.3 Features and flavors

A flavor is a set of features of the crate `ferroui-avalonia-native`; `bindings/native-platforms.json` says which platform has which.
`linux-x64`, `release-unwind`, before the exports were narrowed (13 December 2026):

| Flavor | Renderers | Library | Package |
|---|---|---:|---:|
| `full` | Skia, Vello | 92.66 MB | 31 MB |
| `standard` | Skia; every control, the themes Fluent and Simple | not measured on Linux; 32.31 MB on macOS arm64 with `dist` | not measured yet |
| `vello` | Vello | 64.05 MB | 22 MB |
| `headless` | Vello on the processor, no window system | 55.56 MB | 19 MB |

`quartz` (macOS, iOS), `direct2d` (Windows) and `progpu` have no measurement yet, nor has any flavor on Windows.

#### What a smaller library costs

macOS arm64, `dist`, 25 December 2026, from one source, stripped, with the signature of the linker; as the packages sign it a library is about 0.17 MB smaller.
"Recorded" is with a recording of what runs ([2.6](#26-a-recording-of-what-runs)) and with one body for similar functions. No package is built with any of
these: **`standard` as it ships is 32,270,328 bytes, and 32,100,848 as the packages sign it.**

| Features | Recorded | Less than the row above | What an application loses |
|---|---:|---:|---|
| `standard-macos` | 28,836,168 | 3,434,160 (against what ships) | nothing; what never ran in the recording is slower |
| `compact-macos`: `standard` without `own-markup` and `all-types` | 25,715,208 | 3,120,960 | `FerroNative.CreateByName`, `Create` and `BatchCreate` for the 188 classes that have no class in .NET (`NavigationView`, `TabView`, `RichTextBlock`, `NumberBox`, `ContentDialog`, the storyboards, the visual states); `FerroNative.LoadMarkup` and `FerroCrates.LoadNativeMarkup` answer "not supported"; `RegisteredTypeCount` is smaller. Only `FerroUI.DotNet.Crates` calls these, so an application that references it needs `standard`. The API of the official packages is complete |
| `compact-macos` without `skiasharp` | 25,285,448 | 429,760 | `ISkiaSharpApiLeaseFeature` is absent: no canvas of the renderer for an application, or a control of a package, that draws with SkiaSharp. What such code draws into bitmaps of its own needs the native library of SkiaSharp beside this one (7.49 MB for arm64 in version 4.156.0). The writer of PDF is a part of these functions |

Without a recording, with one body for similar functions, `standard-macos` is 31,263,096 bytes and `compact-macos` 27,035,832. Speed is measured for `standard` alone.

`skiasharp` is a feature of its own since this table: every set that had `skia` has both, so nothing changes for who names a set. **Who lists features one by one with
`skia` and draws with SkiaSharp adds `skiasharp`.** For a set of your own: `--no-default-features --features <list>`, with the list of `compact-macos` in
`bindings/dotnet/native/Cargo.toml` as the start. `scripts/dotnet_size_gate.py` checks that `compact` stays without what it leaves out.

What else is in the recorded `standard` library and could go, so that nobody has to count it again. The first group takes something away, the second needs other tools, and
of the third the bytes are all there are, not what a change would give:

| What | Bytes | Why it is there |
|---|---:|---|
| Tables for unwinding | 336,844 | An exception of the system that passes through functions of FerroUI ends the program without them. They stay |
| The places of panics: file, line and column, 12,285 of them | 294,840 | The text of a crash names the place. To leave them out takes an option of the nightly compiler |
| Code of the standard library that writes a backtrace | 60,152 | Part of the standard library as it is delivered; to leave it out takes one of one's own |
| Functions equal to another that the linker keeps, 7,460 | 252,572 | The compiler marked their address as one that counts |
| The font of the about dialog | 170,012 | The dialog has its own. It is not compressed |
| The growth of hash tables, 229 copies | 121,236 | One for each type of entry |
| Sorts, 64 copies | 86,804 | Those of the frames and of the style engine; the others share one |

Of the 962,140 bytes of exported functions, 3,080 are not called by a package: the library calls them itself.

### 2.4 Symbols for crash reports

What ships has no names. Keep a library with symbols of the same commit, profile and features beside each release, made in the same
build: a later one has other addresses. On macOS and Linux build with `-C strip=none` and strip a copy; on Windows keep the `.pdb`
beside the library.

### 2.5 Folders of the machine it was built on

A panic tells the place in the source it came from. For a generic function of another crate rustc writes the whole path of it into the library:
the folder of the build and of the registry of Cargo, with the name of the user in it. The library of 22 December (`standard`, `dist`) has 188
such texts, 12,114 bytes.

`scripts/native_build.py` compiles every crate with these folders left out, so that a panic tells `src/FerroUI.Base/visual.rs` and not where
that was. It gives rustc the option through a wrapper (`scripts/rustc_without_paths.sh`), as a build script is run again when the flags of all
crates change, and the one of `skia-bindings` builds Skia. A crate that was compiled before keeps its paths: what is packed is built in a new target
folder. The manifest of a library has the number of paths left in it, and `native_build.py verify`, which runs before the packages are made,
refuses one that has any. On Windows the option is given in CI alone.

An archive (`--include-static`, iOS, the browser) is checked for the sources of Rust: one of 22 December, without link-time optimization, names 1,077 of
them. It also has the objects of C++, which the build scripts compile and the wrapper does not reach. One text there names a folder, a header of Skia.

**State:** the wrapper and the check have tests; no library is built with them yet.

### 2.6 A recording of what runs

The compiler does not know which functions run often. With a recording it does: what ran is made for speed, and what never ran is made small.

```bash
python3 scripts/dotnet_profile.py record --folder <folder>    # prints the wrapper of rustc for a library that counts (RUSTC_WORKSPACE_WRAPPER)
python3 scripts/dotnet_profile.py run --folder <folder> --library <that library>
python3 scripts/dotnet_profile.py merge --folder <folder> --rare 100
python3 scripts/native_build.py build --rid host --crate dotnet --flavor standard --recording <folder> --out stage
```

`standard`, macOS arm64, `dist`, from the same source:

| | Without: what the packages have | With a recording |
|---|---:|---:|
| The library, as the packages sign it | 32.10 MB | 28.67 MB, calculated from 28.84 MB with the signature of the linker |
| Instructions of the 120 operations of the .NET benchmarks, geometric mean | 1 | 0.907 |
| Operations that need over 0.5 % more, less | | 2 (3.4 % and 1.0 %), 92 |
| The start of the application of the benchmarks until two windows were shown | 110 ms | 110 ms |

**State:** no package is built this way, and nothing changes without the option. What it asks for:

- **Every release makes its own.** A function that changed since the recording was made is built as if there were none. A release builds the library twice
  and runs the programs in between.
- **A machine with a screen**, as the programs open windows and draw with the GPU.
- **What the programs do not run is slower**, by a third in a small library made for this ([binary-size.md](binary-size.md), section 4.42). `run` therefore shows every
  control with each theme. What only one kind of application does (a large document, right-to-left text, a method of input for Chinese) is not in it yet.
- **`llvm-profdata` that knows the format of the compiler.** The numbers above are of rustc 1.90 (LLVM 20), for which the one of LLVM 22 serves. A program built with
  rustc 1.100.1 (LLVM 23) writes a newer format, which those of LLVM 22 and of Apple's tools (21) refuse. CI builds the packages with the newest stable compiler, so a
  release needs the one that belongs to it: the component `llvm-tools`, as `perf.yml` installs it. `merge` looks there first and says so when no tool fits.
- The names of crash reports: similar functions share a body on macOS, which has the name of one of them with `.Tgm` behind it.

Not checked: a recording for Linux and Windows, and whether one made on macOS serves them.

## 3. How to check it

| Question | Command |
|---|---|
| What does the application ship? | `du -sh` of the published folder, and `ls -lS` in it for the largest files |
| What is the library made of? | `size -m <library>` (macOS), `size -A` (Linux), `dumpbin /headers` (Windows) |
| Which crates and generic functions? | `python3 scripts/symsize.py <library with symbols>` |
| What does it export? | `nm -gU <library>` (macOS), `nm -D --defined-only` (Linux); the C# calls what `python3 scripts/dotnet_linker.py --list` prints |
| What keeps something in it? | `scripts/irpaths.py` and `scripts/ircut.py` over the module of a build in one unit ([binary-size.md](binary-size.md), section 2) |

## 4. What not to do

- **Do not measure `fast-release`.** It has no link-time optimization and is there to build fast. Its size says nothing about what ships.
- **Do not switch off features of the library to make it smaller** where trimming or a flavor does it: an application, or a package it
  uses, then fails when it first asks for what is missing. Choose a flavor; it is tested as a whole.
- **Do not strip a library for macOS with `llvm-objcopy`.** It breaks the alignment of the table of names, which the loader refuses;
  `native_build.py` lets the linker strip.
- **Do not ship more than one platform by accident.** Publish with `-r`, or set `FerroUINativeRids`.
- **Do not compress the executable** with a packer: every start then unpacks it, and its pages are no longer shared or dropped.
