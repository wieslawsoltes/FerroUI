# Shipping the C ABI, Dock, Ribbon and FerroBoard (#1578)

0.7.0 ships the parts of FerroUI that are built and tested in the repository but not released:

- the C ABI with its generated bindings;
- the Osprey Native host;
- Dock;
- Ribbon;
- FerroBoard.

This note is the design the implementation follows. It records the decision on each question of #1578, what was
measured, and what is left to measure. docs/release.md describes the release as it is; each part moves there as it
lands.

The versions are settled by #1579: every crate of the repository, the component workspaces included, is released at
the version of the framework.

## 0. The decisions

| Question | Decision |
| --- | --- |
| C ABI for Rust builds | `ferroui-capi` is published on crates.io, with its header in the package. |
| C ABI for other languages | Prebuilt libraries in one archive per target on the GitHub release: a dynamic library (all classes, found by name) and two static libraries (all classes; by use). |
| Targets of the archives in 0.7 | macOS arm64 and x86_64 (and a universal dynamic library), Linux x86_64 and aarch64, Windows x64 and arm64, iOS (an xcframework of the static libraries). Android follows in 0.8 (section 1.2). |
| What the libraries link | The desktop platform with Skia (the patched binding of the release, built from source on macOS) and HarfBuzz, statically. No font is bundled: the libraries use the fonts of the system. |
| Library name | `ferroui` on macOS, Linux and iOS (`libferroui.1.dylib`, `libferroui.so.1`, `libferroui.a`), not the crate's `ferroui_capi`. On Windows the crate's names (`ferroui_capi.dll` with its import library): an import library names its DLL, so the DLL cannot be renamed afterwards. |
| Build integration | `ferroui.pc` and `ferroui-static.pc` for pkg-config; `FerroUIConfig.cmake` with the imported targets `FerroUI::ferroui` and `FerroUI::ferroui_static`. |
| ABI version | `FERRO_ABI_VERSION` (1) in the header and `ferro_abi_version()` at run time, as today. The major version of the shared library (SONAME, install name) is the ABI version. |
| Header check | The existing test (the header equals what cbindgen writes) runs in the release. A new script compares the header of the release with that of the last release and fails on a change that is not an addition, unless the ABI version was raised. |
| Bindings in 0.7 | C and C++ (in the archive), Go (a module of the repository, tagged), Osprey (in the archive). C# (NuGet) and Dart (pub.dev) in 0.8: they need accounts and tokens of their registries. |
| Osprey Native host | `ferroui-osprey-native` is published as a crate (library and binary). |
| Dock | 23 crates become 5 published crates (section 2). |
| Ribbon, FerroBoard | Both join the main workspace. They are published by `publish.sh` like every crate, with optional features of the facade (`ribbon`, `board`; and `dock`). |
| FerroBoard's licence | Stays Apache-2.0 (its own `license` and notice). `crates.py check` accepts it for the FerroBoard crates alone. |

## 1. The C ABI

### 1.1 For Rust builds: the crate

`ferroui-capi` is published like every library crate.

- `publish = false` goes.
- It gets the `LICENSE` and `NOTICE-PROJECT.md` links (docs/release.md, section 5) and an entry in
  `[workspace.dependencies]`.
- The package holds `include/ferroui.h` and `cbindgen.toml`.
- Its development dependencies with a path (`ferroui-build`) are named by path without a version, so they stay out
  of the uploaded manifest (docs/release.md, section 1.3).

`cargo build -p ferroui-capi` (or a dependency on it) then builds the static and the dynamic library for any target
the framework supports, with the features of today:

- `desktop` and `type-tables` by default;
- by use: `--no-default-features --features desktop`;
- without a renderer: `--no-default-features --features type-tables`.

`ferroui-osprey-native` is published as well. Without `OSPREY_NATIVE_APP_DIR` it builds and tests without an Osprey
application. An Osprey developer builds it with the variables of its README, from the package as from the repository.

### 1.2 For other languages: prebuilt libraries

One archive per target, attached to the GitHub release: `ferroui-capi-<version>-<target>.tar.gz` (`.zip` on
Windows and iOS), including the browser WebAssembly target `wasm32-unknown-emscripten` (`lib/libferroui.a`,
`lib/libferroui-by-use.a`, `include/ferroui.h`, `web/ferroui.js`, `web/ferroui-loader.js`,
`share/ferroui/emcc-flags.txt`, `share/ferroui/toolchain.json`, and `share/ferroui/samples/browser_hello.c`; #2371).

```text
ferroui-capi-0.7.0-aarch64-apple-darwin/
  include/ferroui.h
  include/ferroui.hpp            the C++ bindings (header-only, bindings/cpp/full)
  lib/libferroui.dylib           dynamic, every class (type tables): for bindings that load it
  lib/libferroui.a               static, every class (type tables)
  lib/libferroui-by-use.a        static, by use (docs/c-abi.md, section 16): the linker keeps the classes the program registers
  lib/pkgconfig/ferroui.pc, ferroui-static.pc
  lib/cmake/FerroUI/FerroUIConfig.cmake, FerroUIConfigVersion.cmake
  share/ferroui/osprey/          the Osprey bindings (bindings/osprey/full)
  share/ferroui/samples/         hello_world.c, gauge.c, gauge.h and a CMakeLists.txt
  LICENSE, NOTICE.md, THIRD-PARTY.md
```

**Static and dynamic, both.**

- **The dynamic library** is what every language with a foreign-function interface loads (Python, C#, Java, Dart,
  Go, Osprey). It exports every call, so it keeps every class whatever the program uses (docs/c-abi.md, section
  16.3). It is built with the type tables, so a binding finds any class by name.
- **The static library with the type tables** links like the dynamic one, for a C or C++ program that looks classes
  up by name.
- **The static library by use** is the smallest program: a program that registers its classes with their entries
  (`ferro_type_<class>()`, which `ferroui_app.h` and the generated C++ bindings call) and is linked with dead
  stripping keeps only those (17.8 MB instead of 36.1 MB for the hello world, measured below).
- A library for one application (docs/c-abi.md, section 17) stays a build from source (`scripts/capi/app_library.py`).
  It depends on the application's manifest, so it cannot be prebuilt.

**Targets.**

| Target | Runner | Archive | In 0.7 |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | macos-15 | `.tar.gz` | yes |
| `x86_64-apple-darwin` | macos-15 (cross) | `.tar.gz` | yes |
| `universal-apple-darwin` | macos-15 (`lipo` of the two) | `.tar.gz`, the dynamic library and the static library with the type tables | yes |
| `x86_64-unknown-linux-gnu` | ubuntu-24.04 | `.tar.gz` | yes |
| `aarch64-unknown-linux-gnu` | ubuntu-24.04-arm | `.tar.gz` | yes |
| `x86_64-pc-windows-msvc` | windows-2025 | `.zip` (`ferroui_capi.dll` with `ferroui_capi.dll.lib`, `ferroui_capi.lib`) | yes |
| `aarch64-pc-windows-msvc` | windows-11-arm | `.zip` | yes |
| iOS (`aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios`) | macos-15 | `ferroui-capi-<version>-apple-ios.zip`: `FerroUI.xcframework` of the static library with the type tables (an iOS application links statically), the two simulators one slice | yes |
| Android (`aarch64`, `armv7`, `x86_64`) | ubuntu-24.04 with the NDK | per-ABI `libferroui.so`, later an AAR | 0.8 |

`ferro_app_run` starts the desktop platform, so the macOS, Linux and Windows libraries are complete applications.
iOS and Android start through their hosts, not `ferro_app_run` (docs/c-abi.md, section 10). The C ABI has no entry
for those hosts yet. Until it has one:
- the iOS xcframework holds the ABI built without `desktop`, so it has no application entry (`ferro_app_run`
  returns `FERRO_NOT_SUPPORTED`);
- Android waits for that entry and for its AAR packaging.

The entry for the iOS host decides whether iOS is complete in 0.7. Without it, iOS ships in 0.7 as the library of
the ABI, with the entry in 0.8.

**What is linked.** Everything a window needs, statically, into each library:

- the framework;
- the Fluent theme;
- the XAML library;
- the platform of the system;
- Skia, the patched binding of the release: on macOS built from source with the Graphite Metal fix, on the other
  systems rust-skia's binaries of the pinned version;
- HarfBuzz;
- the ICU4X data.

The libraries link to the system only. For a static link, the system libraries are the ones `cargo rustc
--print native-static-libs` names for the target: frameworks on macOS, fontconfig and FreeType on Linux (the X11
libraries are opened at run time), system DLLs on Windows. The pkg-config and CMake files take that list (section
1.3).

No font is in a library: each platform uses the fonts of the system, as the Rust applications do.

**Sizes, macOS arm64.** Measured for this note on an M1, from `main` at f9155bac2.

The profile is `release` (thin LTO), not the shipped `dist` (fat LTO, one code-generation unit, stripped): this
machine has Skia built for `release` alone, and building it for `dist` is a Skia build. A `dist` executable is 10 to
14 % smaller than a `release` one (docs/porting/desktop-performance.md, section 6.2); the first dry run of the matrix
measures `dist` (section 4).

| Library | Static `.a` | `.a`, gzip -9 | Dynamic `.dylib` | stripped (`strip -x`) | stripped, gzip -9 | Build |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| full (type tables, desktop) | 396.1 MB | 97.9 MB | 55.6 MB | 35.3 MB | 11.6 MB | 178 s |
| by use (desktop) | 394.6 MB | 97.5 MB | 47.9 MB | 30.6 MB | 10.4 MB | 162 s |
| no renderer (type tables) | 313.3 MB | 74.5 MB | 40.5 MB | 24.4 MB | 7.4 MB | 143 s |

The C hello world (`samples/CApi/hello_world.c`) linked statically, with dead stripping, then stripped:

| Linked against | As linked | Stripped | `__TEXT` |
| --- | ---: | ---: | ---: |
| the full static library | 57.8 MB | 36.1 MB | |
| the static library by use | 28.1 MB | 17.8 MB | 15.5 MB |

What the numbers mean:

- **The static libraries.**
  - The `release` archive holds the object of every code-generation unit of every crate (2,229 members). Skia is
    11.3 MB of it and HarfBuzz 1.7 MB; the rest is the framework, its generic code once per unit that uses it, and
    the full symbol tables a linker needs.
  - `dist` makes one object of the whole Rust program. Its archive is expected to be a fraction of this; that
    waits for the measurement of the matrix.
  - Either way, a program linked with dead stripping keeps only what it reaches: 36.1 MB for the full library, 17.8
    MB by use.
- **The archive of a target.** With the three libraries of section 1.2 it is about 207 MB compressed in `release`.
  If `dist` leaves the static libraries large, the static library by use moves to an archive of its own, so that the
  common download (header, dynamic library, integration files) stays near 12 MB.

**Build times.** On an M1 (8 cores), with the framework's crates and Skia already built for the gates: 143 to 178 s
for each library. A release runner also builds Skia from source on macOS, as the macOS job of the `C ABI` workflow
does today; the matrix's first run gives that time per target.

**A linker finding, and its fix.** The newest Apple linker (ld-27106, macOS 27.2 SDK) refused to link a program
against the full dynamic library: "mis-aligned LINKEDIT string pool".

- **Where it came from.** The string table of a Mach-O file follows its indirect symbol table, whose entries are 4
  bytes. The full library has 1,089 of them (the library by use has 1,054).
  - The linker pads before the string table, so the library as linked is aligned.
  - The misalignment is made after the link, by `rustc`'s bundled `rust-objcopy` (LLVM objcopy). `rustc` runs it on
    a dynamic library when the profile strips: `release` strips debug information by default, and `dist` strips the
    symbols. `rust-objcopy` rewrites the link-edit data without the 8-byte padding before the string table (Apple's
    own `strip -S` keeps the alignment of an aligned input).
  - With an even count there is nothing to pad. That is why the library by use, the library without a renderer and
    a small Rust `cdylib` were not affected, and why `strip -x` by hand and the classic linker showed the same thing.
  - The newest linker is the first to refuse such a file as an input; the `C ABI` workflow's macos-15 runner accepts
    it.
- **The fix.** Both source builds (`Cargo.toml` and `src/FerroUI.CApi/build.rs`, #2258) and `capi_package.py` hand
  stripping of the dynamic library to the linker instead of `rust-objcopy`:
  - `-Wl,-x` (no local symbols) and `-Wl,-S` (no debug information) via `cargo::rustc-cdylib-link-arg` on Apple
    targets;
  - `strip = "none"` for `ferroui-capi` in the stripping profiles (`release`, `dist`, `dist-pgo`), so `rustc` does
    not rewrite the Mach-O file after linking.

  The library is the same size, 35.3 MB in `release`. Its string table is aligned. With the newest linker, programs
  link against it, and the C tests of the ABI and the hello world run against it.
- **The check stays.** `capi_package.py` fails on a Mach-O library whose string table is not 8-byte aligned, and
  `capi-test` links the archive's dynamic library on each runner (section 1.7).
- **Beyond the C ABI.** Any dynamic library built with a stripping profile on macOS is affected the same way when a
  program links against it. The release ships no other one. A Rust application is an executable, which nothing links
  against.

**Not measured here.** The other targets need the Rust standard library of the target and Skia built for it, and
neither is on the machine of this note (only `aarch64-apple-darwin` is installed, and Skia is built for it alone).
Fetching them is a download, which waits for the owner. The first dry run of the matrix (section 4) measures them and
writes the same table for every target into this section.

### 1.3 Build integration

**pkg-config.** `ferroui.pc` links the dynamic library; `ferroui-static.pc` the static library with its system
libraries in `Libs.private`:

```text
prefix=${pcfiledir}/../..
includedir=${prefix}/include
libdir=${prefix}/lib

Name: FerroUI
Description: The C ABI of FerroUI
Version: 0.7.0
Libs: -L${libdir} -lferroui
Cflags: -I${includedir}
```

`${pcfiledir}` makes the archive relocatable: it works wherever it is unpacked, with
`PKG_CONFIG_PATH=<archive>/lib/pkgconfig`.

**CMake.** `find_package(FerroUI 0.7 CONFIG)` with `CMAKE_PREFIX_PATH=<archive>` gives:

- `FerroUI::ferroui`, the shared library, with its include directory;
- `FerroUI::ferroui_static`, the static library with the type tables and the system libraries of the target
  (frameworks on macOS);
- `FerroUI::ferroui_by_use`, the static library by use.

`FerroUIConfigVersion.cmake` accepts the same major and minor version: before 1.0 a minor version may change the
Rust API, and the C ABI has its own version.

Both are written by one script, `scripts/release/capi_package.py`, from the target's link line. For a static link that
line is `cargo rustc --print native-static-libs`, so it cannot drift from what the library needs.

### 1.4 ABI versioning

- **The version.** `FERRO_ABI_VERSION` in `ferroui.h` is 1, and `ferro_abi_version()` returns it. A binding checks it
  before its first call, as the generated ones do. The rules are the header's:
  - an addition (a function, a constant, an enumerator) keeps the version;
  - a change or a removal raises it by one;
  - `scripts/release/capi_abi_check.py` holds every pull request to them against main, for `ferroui.h` and the
    headers of the generated areas alike, in the required job `C ABI
    quality guard` of `capi.yml` (docs/c-abi.md, section 20): a version raised without a break fails as a break
    without a raise does.
- **The shared library's name carries the ABI version.** Then two ABIs can be installed side by side, and a program
  never loads a library with another ABI:
  - Linux SONAME `libferroui.so.1`, with `libferroui.so` linking to it;
  - macOS install name `@rpath/libferroui.1.dylib` (the archive holds `libferroui.dylib` linking to it);
  - Windows `ferroui_capi.dll` (Windows has no SONAME). A raised ABI version renames the crate's library (`[lib]
    name`) to carry it, from version 2 on.
- **The crate's version and the ABI's are independent.** The library of 0.7.0 and of 0.8.0 both have ABI 1 as long as
  the C surface only grows.
- **The check.** `cargo test -p ferroui-capi --lib header` already fails when `ferroui.h` differs from what cbindgen
  writes from the sources; the release workflow runs it at the tag. New: `scripts/release/capi_abi_check.py <old
  header> <new header>`.
  - It parses the functions, structures, constants and enumerators of both headers.
  - It fails on any change other than an addition, unless `FERRO_ABI_VERSION` was raised.
  - The release compares with the header of the last release (from its archive), and the continuous integration with
    that of `main`.

### 1.5 Generated bindings

The bindings are generated from one API model (bindings/README.md).

| Language | Ships as | In 0.7 |
| --- | --- | --- |
| C | `ferroui.h` in the archive and in the crate | yes |
| C++ | `ferroui.hpp`, header-only (bindings/cpp/full), in the archive | yes |
| Go | the module `github.com/wieslawsoltes/FerroUI/bindings/go`, tagged `bindings/go/v0.7.0`; cgo links the archive through pkg-config | yes |
| Osprey | `share/ferroui/osprey/` in the archive, with the `selectionFingerprint` check | yes |
| C# | a NuGet package with the libraries of every target as runtime assets (`runtimes/<rid>/native`) | 0.8 (the NuGet account and key) |
| Dart | a pub.dev package that loads the dynamic library | 0.8 (the pub.dev publisher) |
| Python, Swift, Zig | not generated yet | later |

A selection (bindings for one application's manifest) is generated by the application's build from the model, which
ships in the archive (`share/ferroui/model/ferroui-api.json`) with the generator scripts.

### 1.6 Licences and notices

Each archive holds:

- `LICENSE` (MIT);
- `NOTICE.md` of the repository;
- `THIRD-PARTY.md`.

`scripts/release/capi_package.py` writes `THIRD-PARTY.md` from two sources:

- `cargo metadata` of the build, the Rust crates linked into the library with their licences (MIT, Apache-2.0,
  BSD-3-Clause, Unicode-3.0 for the ICU4X data, Zlib);
- the native notices, as `ferroui-native/native/NOTICE.md` lists them: Skia (BSD-3-Clause), HarfBuzz (the Old MIT
  licence), and the libraries Skia builds in (libpng, zlib, libjpeg-turbo, libwebp, expat, FreeType on Linux), with
  their licence texts.

The iOS library is built without `desktop`, so it has neither Skia nor HarfBuzz: its `THIRD-PARTY.md` lists the
crates alone, and the native notices follow the crates the library links.

No font is bundled, so no font licence is needed. FerroBoard is not in the C ABI library.

### 1.7 Tests against the artifacts

A job of the release workflow per target, after the archives are built:

1. Unpacks the archive into a fresh directory.
2. Builds `share/ferroui/samples/hello_world.c` three ways:
   - with the archive's pkg-config files (dynamic and static);
   - with its CMake package config;
   - with the static library by use.
3. Runs the C tests of the ABI (`abi_test.c`, no window) against each.
4. Runs the hello world for three seconds where a display exists (macOS; Linux under Xvfb; Windows).

The universal macOS archive builds its samples for both architectures (`CMAKE_OSX_ARCHITECTURES`) and runs the C tests
of the ABI as each, x86_64 under Rosetta.

iOS links the C tests of the ABI (`abi_test.c`, which needs no window) against each slice of the xcframework and runs
them in a simulator (`xcrun simctl spawn`); the x86_64 simulator program is linked, not run. A program that shows a
window needs the host entry (section 1.2). This replaces a test application built with `xcodebuild build`: it needs no
Xcode project in the repository, and it runs the checks of the ABI, which an application could not do without the host
entry.

The continuous integration does the same for macOS arm64 and Linux x86_64 on pull requests that change the ABI
(`capi.yml`), from archives built in the job.

## 2. Dock

### 2.1 From 23 crates to 5

The 23 crates follow the projects of the original, one crate per project, and Dock is published as five. Numbers are
lines of Rust without tests.

| Published crate | Made of | Lines |
| --- | --- | ---: |
| `ferrodock-model` | `ferrodock-model`, `-controls-recycling-model`, `-runtime`, `-markup-extension` | 28,531 |
| `ferrodock-model-reactiveui` | `ferrodock-model-reactiveui`, `-model-reactiveui-services` | 34,457 |
| `ferrodock` | `ferrodock-ferro`, `-model-ferro`, `-settings`, `-controls-deferred-content-control`, `-controls-proportional-stack-panel`, `-controls-recycling`, `-controls-recycling-model-ferro`; the themes `fluent` and `simple`, `browser` (a feature each); `diagnostics` (a feature); the ReactiveUI view models `-model-reactiveui-ferro`, `-model-reactiveui-services-ferro` (feature `reactiveui`) | 84,214 |
| `ferrodock-serializer-json` | `ferrodock-serializer-system-text-json`, with `-serializer-system-text-json-reactiveui` as its feature `reactiveui` | 6,998 |
| not published | `ferrodock-serializer-system-text-json-generators`, `-generators-rust`: compile-time tools of the repository that no other crate depends on | 7,122 |

Why these five:

- **The model is a crate.** It is the part with no FerroUI dependency: an application can keep its layout state, its
  tests and its serialisation in it without the controls.
- **ReactiveUI is a crate.** It is the original's second model, and an application uses one of the two.
- **The controls are one crate.** The four small control crates (233 to 3,134 lines), the settings and the bindings
  of the model to FerroUI have no user apart from the controls. Every theme of the controls needs all of them.
- **The themes are features.** Each theme is under 1,100 lines, and a feature leaves out the markup of the themes an
  application does not use, which is the size that matters (#581). The diagnostics are a feature for the same reason.
- **The serializer drops `system-text-json` from its name.** That names .NET's JSON library, which is not what the
  crate uses. The format is JSON, and the types keep their .NET-shaped names (`DockSerializer`) as every API of
  FerroUI does.

### 2.2 Public API review

Before the crates are merged, a review pass covers:

- names (.NET-shaped classes, methods and properties; Rust types and mechanisms);
- `pub` items that only the other Dock crates use, which become `pub(crate)` after the merge;
- the documentation of every public item, which docs.rs shows.

The merge itself removes most of what is public today only because another Dock crate needs it.

### 2.3 Facade

The facade gets a feature `dock` (`ferroui::dock`, re-exporting `ferrodock`), plus `dock-reactiveui` and
`dock-serializer`.

## 3. Ribbon and FerroBoard

### 3.1 Into the main workspace

Both join the members of the root manifest. Then:

- `publish.sh`, `crates.py` (order, checks, sizes), the README table and the continuous integration's package check
  cover them, with no second pipeline;
- the facade can name them (a crate of another workspace cannot be one of its dependencies).

What changes:

- The libraries take `version.workspace = true` and the other inherited keys.
- The samples and consumer tests stay members with `publish = false`. Their native and browser builds keep their
  scripts.
- The component workspaces' own `[workspace]` sections go; their lock files merge into the root `Cargo.lock`.
- Their `[workspace.dependencies]` move to the root, which pins them already (`wasm-bindgen`).
- `ferroribbon` names `ferroribbon-core` today by path with no version, and `ferroribbon-core` is `publish = false`:
  `ferroribbon` could not be published at all. `ferroribbon-core` is published too, with a workspace dependency.

The root's `exclude` drops `components/FerroBoard` and `components/FerroRibbon`, so `cargo` sees them. A full
workspace build grows by them. The root manifest has no `default-members` (a plain `cargo build` at the root builds
every member), so the components' default members have no counterpart there. What they protected, runs that do not
build the samples and their backends, is kept by naming the crates:

- the workspace runs of the continuous integration and of the release leave the components out (`--exclude
  'ferroboard*' --exclude 'ferroribbon*'`);
- FerroBoard is tested by `components/FerroBoard/scripts/check_component.py`, which names its libraries, its sample
  and its consumer;
- Ribbon is tested by `ferroribbon.yml`, which names its libraries and consumers (its former default members), then
  its sample and its native probe.

The browser and native hosts of FerroBoard (`samples/FerroBoard.Browser`, `.iOS`, `.Android`,
`tests/FerroBoard.Native.Android`) and its consumer (`tests/FerroBoard.Native.Consumer`) were workspaces of their own
with their own lock files; they are members too, and their `--manifest-path` commands work unchanged.

### 3.2 The crates

| Crate | Published | Feature of the facade |
| --- | --- | --- |
| `ferroribbon-core` | yes | (through `ribbon`) |
| `ferroribbon` | yes | `ribbon` |
| `ferroribbon-platform` | yes | (through `ribbon`) |
| `ferroboard-core` | yes | (through `board`) |
| `ferroboard-core-ferro` | yes | (through `board`) |
| `ferroboard-controls` | yes | `board` |

Ribbon is ICU-free in the browser since #1547 (`browser-icu` opt-in), and `usvg` is optional since #1567, so the
feature `ribbon` adds no ICU and no SVG unless asked for.

### 3.3 FerroBoard's licence

FerroBoard is Apache-2.0, and that stays: it is the licence its code was contributed under.

- Its crates state `license = "Apache-2.0"`, carry the Apache-2.0 text as their `LICENSE`, and keep `NOTICE.md` (the
  Apache NOTICE convention) and the project's `NOTICE-PROJECT.md`.
- `crates.py check` takes `license` from a list of allowed values per crate: MIT for all, Apache-2.0 for the
  `ferroboard-*` crates. Two more crates state an expression with MIT, which the list names: `ferroribbon` (`MIT AND
  Apache-2.0`, for the Apache-2.0 portions its notice names) and `ferroui-themes-material` (`MIT AND Apache-2.0 AND
  OFL-1.1`, for the fonts and icons it embeds). An Apache-2.0 crate must carry `NOTICE`, a link to the component's.
- The facade stays MIT. Its feature `board` depends on Apache-2.0 crates, which the README table and the
  documentation of the feature say.
- A C ABI library never includes FerroBoard (section 1.6).

## 4. Release pipeline

| File | Change |
| --- | --- |
| Root `Cargo.toml` | The component members; `ferroui-capi`, `ferroui-osprey-native`, the five Dock crates and the six component crates in `[workspace.dependencies]`; the facade's features. |
| `scripts/release/crates.py` | The licence list (section 3.3); the components in `order` and `check`. |
| `scripts/conventions/size-rules.py` | The duplicate-version check of each component workspace becomes part of the main workspace's check: the component crates join the facade's graph through their features. |
| `scripts/release/publish.sh` | Nothing new: it publishes the members of the workspace that are not `publish = false`. The 12 new crates join its order. |
| `scripts/release/capi_package.py` (new) | Builds the libraries of a target. It renames them (section 1.2), sets the install name or SONAME, and writes the pkg-config and CMake files, `THIRD-PARTY.md` and the archive with its SHA-256. |
| `scripts/release/capi_abi_check.py` (new) | Compares two headers (section 1.4). |
| `.github/workflows/release.yml` | Two new jobs. `capi-binaries`: a matrix over the targets of section 1.2; it builds the archive with `capi_package.py` and uploads it as a workflow artifact. `capi-test`: a matrix over the same targets; it tests each archive as section 1.7 says, and on a release uploads it to the GitHub release (`gh release upload`, like the Skia binding archive). The `publish` job waits for both. For the Apple archives: `capi-universal` makes the universal macOS archive from the two macOS archives (`capi_package.py --universal`), which `capi-test` tests with the others; `capi-ios` builds the xcframework (`capi_package.py --xcframework`) and `capi-test-ios` tests it. |
| `.github/workflows/capi.yml` | The header check against `main` (`capi_abi_check.py`); the archive of macOS arm64 and Linux x86_64 built and tested as in the release. |
| `README.md` | The crate table (`readme-crates-table.sh`) lists the new crates in their groups: `tools` for the C ABI, `controls` for Dock, Ribbon and FerroBoard. A new section "From C and other languages" links the archives and docs/c-abi.md. |
| Website and docs | docs/getting-started.md and the site get the C ABI archive, the Go module and the three components. docs/c-abi.md, section 1 gets "Getting the library" (archive, pkg-config, CMake). docs/release.md gets the new jobs and the licence list. |

The dry run of the release (`publish.sh --dry-run`, and the release workflow run on a branch without publishing)
includes all of them before 0.7.0 (#1578, step 4).

## 5. Order of the work

**State of step 4.** Ribbon and FerroBoard are members of the workspace, with the licence list of section 3.3 and the
facade's features `ribbon` and `board` (modules `ribbon`, `ribbon_core`, `board`, `board_core`, `board_core_ferro`).
The component lock files are gone; the root lock file takes their crates with `cargo update --offline -w` on a machine
that has built them, so that nothing is downloaded.

**State of step 2.** Step 2 is in a draft pull request stacked on this note. It covers:
- the crates published;
- `capi_package.py` and `capi_abi_check.py` with its tests;
- the `capi-binaries`, `capi-test` and `capi-abi` jobs for the six desktop targets;
- the header check in `capi.yml`;
- docs/c-abi.md, section 1.1.

The packaging was run on macOS arm64 with `release`. Its samples were built with the archive's CMake config, and
the C tests of the ABI passed against its static library (243 checks). The programs were 36.1 MB stripped with the
full library and 17.9 MB by use. Its dynamic library is stripped by the linker (section 1.2): with the newest Apple linker,
programs link against it, and the C tests of the ABI (243 checks) and the hello world run with the dynamic, the
static and the by-use library.

The Apple archives are in a second draft pull request:
- `capi_package.py --universal`: the universal macOS archive from the two macOS archives, the dynamic library and the
  static library with the type tables each a `lipo` of both, checked for both architectures, with pkg-config and
  CMake files without the library by use;
- `capi_package.py --xcframework`: the static library with the type tables for the three iOS targets, built without
  `desktop`, the two simulators one slice, `FerroUI.xcframework` made with `xcodebuild -create-xcframework`, its
  `Info.plist` checked (one device and one simulator slice, their architectures, the library and the headers of
  each), and the archive `ferroui-capi-<version>-apple-ios.zip`;
- the `capi-universal`, `capi-ios` and `capi-test-ios` jobs, and the universal entry of `capi-test` (section 1.7);
- the unit tests of the packaging logic (`scripts/release/test_capi_package.py`);
- docs/c-abi.md, section 1.1.

It is not built or run yet: the build Mac runs the unit tests, the packaging of both archives and the C tests against
them before the first dry run.

Left for later pull requests:
- the first dry run of the matrix, which measures `dist` and the other targets, the Apple archives among them;
- the library by use for iOS (the xcframework has the library with every class), which waits for the host entry
  of section 1.2.

1. This note.
2. The C ABI: the crates published; `capi_package.py` with the pkg-config and CMake files; `capi_abi_check.py`; the
   `capi-binaries` and `capi-test` jobs; README and docs.
3. Dock: the merge to five crates, the API review, the facade's `dock` features.
4. Ribbon and FerroBoard into the main workspace, the licence list, the facade's `ribbon` and `board`.
5. The dry run with all of them.
