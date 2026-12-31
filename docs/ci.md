# Continuous integration: which checks a pull request runs

A pull request runs only the checks that build, test or run a file it changes. The macOS
runners are the scarce resource (their jobs wait in a queue for hours when every pull request
asks for them), so the workflows that need one run only for the areas they test. A push to
main, the nightly runs and the runs started by hand (`gh workflow run <file> --ref <branch>`)
run everything, as before: no check of main was removed.

## 0. The policy: validate locally, CI once per stack

The runners are limited, so CI is the last check of a change, not the place to find out whether
it builds:

- **Validate locally first.** Build and test the areas the change touches on a development
  machine before pushing (`scripts/ci/changed_areas.py` lists the jobs CI would run, and the
  workflows hold their commands).
- **Drafts run nothing.** Every pull request workflow skips its jobs while the pull request is a
  draft, and starts when it is marked ready for review (`ready_for_review`). Open pull requests
  as drafts, and the parts of a stack as drafts.
- **Only the top part of a stack is marked ready.** It runs the checks of every file of the whole
  stack; a part with an open pull request above it runs nothing heavy, even when it is ready.
- **Land the stack when the top is green**: `scripts/stack/stack.py land <top>`
  (docs/stacked-pull-requests.md).
- **One run per commit.** A push to a branch other than main starts no workflow by itself: only
  its pull request does, and a newer push cancels the run of the one before it. Pushes to main,
  the nightly runs and runs started by hand keep their full coverage.

A full run of a workflow on a draft or on a lower part of a stack is a run by hand:
`gh workflow run <file> --ref <branch>` (every job of the workflow, as on main). To run the checks
of a pull request again as the top of its stack, `gh pr ready <number> --undo && gh pr ready <number>`.

### The pull request gate

`.github/actions/pr-gate` decides for every pull request workflow whether its heavy jobs run: not
for a draft, and not for a part of a stack with an open pull request above it (not labelled
`stack-independent`); every other event runs them. In the workflows of one area it is the first
job, `Pull request gate`, which is itself skipped for a draft (so a draft starts no runner at all),
and every other job needs it. In `ci.yml` it is a step of `Changed areas`, which a draft skips.

## 1. The CI workflow

`.github/workflows/ci.yml` has a first job, `Changed areas`, which decides which of the other
jobs a pull request needs (`scripts/ci/changed_areas.py`), and a last one, `CI result`, which
sums the run up in one check:

| Job | Runner | Runs on a pull request |
| --- | --- | --- |
| Changed areas | Linux | always, except for a draft |
| Source conventions and packages | Linux | always, except for a draft and a part of a stack with a part above it (the top part runs it on a head with that code) |
| API gate (cargo-semver-checks) | macOS | a file under `src/` changes (the rule of the gate) |
| Build and test (Linux, the workspace) | Linux | a package of the workspace that it builds changes |
| Build and test (Linux, the library of FerroUI.DotNet) | Linux | the same: `ferroui-dotnet-native`, and the engine built for another language (`language-binding`) |
| Build and test (macOS, the native platform) | macOS | a package of the native platform or one they build changes |
| Build, test and smoke run (Windows platform backend) | Windows | a package that the Windows job builds changes |
| Check (browser, wasm32-unknown-emscripten) | Linux | a package of the browser catalog changes |
| Build and test (Linux, X11 under Xvfb) | Linux | a package of the X11 platform or one it builds changes |
| CI result | Linux | always, except for a draft: fails when a job failed or was cancelled |

The rule is the same for every job. The script describes each job by the packages it builds
(the `-p` of its steps, with their features, and whether it builds their tests), and the target
it builds them for (Linux, macOS, Windows, `wasm32-unknown-emscripten`). From the manifests of
the workspace (`cargo metadata --no-deps`) it works out every package the job compiles: the
dependencies of the roots on paths, with the optional ones the features turn on and the
platform-specific ones of the target (`[target.'cfg(windows)'.dependencies]` is not compiled
by the macOS job). A changed file belongs to the package whose directory holds it, and also to
every package whose sources name it with a path (`#[path = "../../scripts/perf/x.rs"]`,
`include_str!("../../docs/porting/data/x.tsv")`, a test fixture under `tests/media`); a name
in a test file of a package only reaches the jobs that build the tests of that package. A job
runs when one of the packages of the changed files is in its set, or when the pull request
changes a script that the job runs itself:

| Changed path | Jobs of ci.yml beyond the conventions |
| --- | --- |
| `docs/**`, `*.md` (outside a package), another workflow | none |
| `.github/workflows/ci.yml`, `.github/actions/**`, `Cargo.toml`, `Cargo.lock`, `.cargo/**`, `scripts/ci/**`, `external/**` | every job |
| a file in no package and in no area below (for example a new top-level file) | every job |
| `src/FerroUI.Base`, `src/FerroUI.Controls`, `src/Markup`, `src/Skia`, `src/FerroUI.Metal`, the Fluent and WinUI themes, TreeDataGrid, LiveCharts, `samples/ControlCatalog` | every job, the API gate for those under `src/` (the catalog and the desktop entry point build them everywhere) |
| `src/Vello/**` | API gate, Linux, Windows (ferroui-win32 tests with Vello); plus `vello.yml` and `browser.yml` |
| `src/FerroUI.Native/**`, `native/FerroUI.Native/**` | API gate, Linux, macOS |
| `src/Windows/FerroUI.Win32/**` | API gate, Linux, Windows |
| `src/FerroUI.X11/**`, `src/FerroUI.Wayland/**` | API gate, Linux, X11 (plus `wayland.yml`) |
| `src/Browser/FerroUI.Browser/**` | API gate, Linux, browser (plus `browser.yml`) |
| `src/iOS/**`, `src/Android/**` | API gate, Linux (plus `ios.yml`, `android.yml`) |
| `src/FerroUI.Themes.MacOS/**`, `src/FerroUI.Themes.Material/**` | API gate, Linux (plus their theme workflows) |
| `src/FerroUI.Designer*/**`, `src/Pretext/**`, `src/ProTranslate/**`, `src/Dock/**`, `src/FerroUI.Controls.Charts/**`, `src/FerroUI.Rendering3D/**` | API gate, Linux (plus their own workflows) |
| `src/FerroUI.View/**` | API gate, Linux, Windows (the HelloWorld samples) |
| `samples/WinUIGallery/**` | Linux (plus `winui-gallery.yml`) |
| `components/**` | Linux (the FerroBoard step); the crates of the components are packages of the workspace, so the jobs that build them or a package that depends on them (the catalog) run too. The workspace run of the Linux job leaves them out (`--exclude 'ferroboard*' --exclude 'ferroribbon*'`): FerroBoard has its own step, Ribbon `ferroribbon.yml` |
| `bindings/dotnet/native/**` | Linux: the library of the .NET packages has a step of its own. It turns on features no application in Rust has, two of which take something away (`original-names`, `compiled-documents`), and features unify, so the run of the workspace is without it. The same step runs the tests of the base, the controls and the headless platform with `language-binding`, which they have tests for (plus `browser.yml`, `android.yml`) |
| `scripts/x11/**` | X11 |
| `scripts/browser/**`, `scripts/build-browser.sh` | browser (plus `browser.yml`) |
| `scripts/windows/**`, `scripts/winui/**`, `scripts/winui-theme/**`, `scripts/text-quality.py` | Windows |
| `scripts/api-gate/**` | API gate |
| any other script (`scripts/perf`, `scripts/release`, ...) | none (the conventions run the ones they use) |

The table is what the script answers for those paths today; the script itself is the
reference, and it follows the manifests: a new dependency changes the jobs of a package without
an edit here. To ask it about files of a branch:

```sh
git diff --name-only origin/main... | python3 scripts/ci/changed_areas.py --files -
echo src/Vello/FerroUI.Vello/lib.rs | python3 scripts/ci/changed_areas.py --files -
```

It prints `job=true|false` for each job, and the reason for each (the first file and the
package that made the job run) on the standard error; in CI the reasons are the summary of the
`Changed areas` job. Every job runs when the event is not a pull request, when the list of
files is not complete (the API of GitHub lists at most 3000 files), when the manifests cannot be
read, or when the script fails. Its tests (`scripts/ci/test_changed_areas.py`) run in the
conventions job.

A job that a pull request does not need is skipped and shows as a skipped check. No check is
required by a branch protection rule of main today; if one is set, `CI result` is the check to
require: it passes when the jobs a pull request does not need were skipped, and fails when one
failed or was cancelled.

The Windows job keeps a rule of its own inside it: its long steps that test Windows alone (the
teardown loops, the HelloWorld samples, the IntegrationTestApp, GpuInterop, the WinUI theme
gallery) run on a pull request only when the Windows sources change.

The catalog screenshot step retries the Cargo build once if the prebuilt Skia download returns
HTTP 618. The build remains required before the rendering and composition checks run.

A pull request that changes the documentation alone (`docs/**`, Markdown) does not start the CI
workflow, except for the data under `docs/` that tests read (`docs/porting/data/**`,
`docs/designer/samples/**`) and `docs/threading-architecture.md` (which triggers the fast
multithreading documentation and invariant gate in the `conventions` job without starting any
build jobs).

### Multithreading documentation gate and quick tests

The `conventions` job runs two fast multithreading checks on every pull request (under two seconds,
with no Rust or WebAssembly compilation):

- `python3 scripts/conventions/mt_gate.py` (tested by `scripts/conventions/test_mt_gate.py`):
  checks `docs/threading-architecture.md` completeness and repository path validity alongside source
  invariants `MT-1` through `MT-8` (COI service-worker activation and anti-downgrade rules,
  worker-safe ProGPU idle prewarm, zero-warning `SharedArrayBuffer` detection, deferred early WebGPU
  acquisition, device-loss and off-worker guards, off-UI-thread async bitmap decoder parity across
  all six rendering backends, `CommittedBatch: Send` and per-platform compositor threading models,
  and ProGPU native browser pipeline store isolation).
- `node --test scripts/browser/tests/mt_loader_unit.test.mjs`: runs behavioral unit tests directly
  against `scripts/browser/threads/ferroui-loader.js`, `scripts/browser/threads/ferroui-threads.js`,
  `ferroui.ts`'s `registerServiceWorker`, and `ferroui-sw.ts`'s isolation headers.

**A part of a stack.** A pull request with an open pull request based on its branch runs only the changed-areas job and leaves the conventions and the build and test jobs to the top part, whose head contains its code. The jobs of a part based on another branch follow every file the stack changes up to that part, not only its own diff: the comparison of the head with `main` (`main...head`), which is the diff against the merge base of the two, so a merge of `main` into the part does not add main's changes to it; more than the 300 files the comparison lists runs every job. The check `Reduced CI (the pull request above runs the full checks)` marks such a run, and `scripts/stack/stack.py` does not land a top part whose latest run has it (`gh pr ready <number> --undo && gh pr ready <number>` runs the full checks on that head). A pull request based on the branch that is not a part of the stack carries the label `stack-independent`. See docs/stacked-pull-requests.md.

**A stack.** GitHub filters `on.pull_request.paths` on the diff of a pull request against its base
branch. For a part above the bottom of a stack that diff leaves out the parts below it, and when
`main` was merged into that part and not into the one below, it holds all of main's recent changes
and starts nearly every workflow. The workflows of one area therefore start by themselves only on
pull requests based on `main` (`on.pull_request.branches: [main]`). A pull request based on any
other branch starts `.github/workflows/stack-top.yml` instead: when it is not a draft and has no
open pull request above it, its job `The workflows of the stack` lists the files of the stack
(`main...head`, as above) and calls each workflow of one area whose `paths` match one of them
(`scripts/ci/stack_workflows.py`; every such workflow also has `on.workflow_call`). It calls
`ci.yml` too when the own diff of the top part did not start it (a top part that changes the
documentation alone). The checks of the called workflows show on the top part as
`Stack top / <workflow> / <job>`, so the top part's checks cover every file of the stack, which is
what `scripts/stack/stack.py land` decides on.

## 2. The workflows of one area

The other workflows start on a pull request based on `main` only when it changes their own paths
(`on.pull_request.paths`), so a pull request shows no check for them otherwise; the top part of a
stack calls them through `stack-top.yml` for the paths of the whole stack. Their first job is the
pull request gate. Each one also runs every night on main or for a push to main (or by hand), which
is where a change of the framework crates they are built on meets them:

| Workflow | Runners | A pull request starts it for | Also runs |
| --- | --- | --- | --- |
| `vello.yml` | macOS | `src/Vello`, `src/FerroUI.Rendering3D`, the Fluent and Simple themes, the classic shell of the catalog, the render backends comparison | nightly |
| `browser.yml` | Linux | `src/Browser`, `src/Vello`, `src/FerroUI.DevTools`, `src/FerroUI.Controls.Repeater`, `samples/ControlCatalog.Browser`, `scripts/browser`, the browser toolchain action | nightly |
| `ios.yml` | macOS | `src/iOS`, `samples/*.iOS`, `scripts/ios` | nightly |
| `android.yml` | Linux | `src/Android`, `samples/*.Android`, `scripts/android` | nightly |
| `wayland.yml` | Linux | `src/FerroUI.Wayland`, `scripts/wayland` | nightly |
| `linuxfb.yml` | Linux | `src/Linux`, `src/FerroUI.Mcp`, `scripts/linuxfb`, `scripts/test-mcp.py` | nightly |
| `editor.yml` | Linux, macOS, Windows | the editor crates (`src/FerroUI.Edit*`, `src/FerroUI.TextMate*`), `samples/EditorDemo*`, `scripts/edit-port`, its browser tests and data, and the text input, IME, EditContext, keyboard and accessibility paths of the browser platform (`src/Browser/FerroUI.Browser`, its `webapp/modules/ferroui`) | nightly |
| `designer.yml` | Linux, macOS, Windows | the designer crates, `samples/DesignerStudio`, `docs/designer/samples` | nightly |
| `pretext.yml` | Linux | `src/Pretext`, `scripts/pretext`, `docs/porting/pretext.md` | push to main (also for the text services of ferroui-base, the facade crate and the headless platform) |
| `protranslate.yml` | Linux, macOS, Windows | `src/ProTranslate`, `samples/ProTranslateDemo` | push to main (also for the binding sources of ferroui-base it uses) |
| `macos-theme.yml` | Linux, macOS 26 | `src/FerroUI.Themes.MacOS`, `scripts/macos-theme`, `scripts/themes` | nightly |
| `material-theme.yml` | Linux | `src/FerroUI.Themes.Material`, the animation and gesture sources it uses, `samples/MaterialThemeGallery`, its scripts | nightly |
| `build-performance.yml` | Linux | the build tooling (scanner, build tasks, XAML loader, `samples/SampleBuild`, `scripts/build-perf`, the browser build scripts, `.cargo/*.toml`) | by hand |
| `charts.yml` | Linux | `src/FerroUI.Controls.Charts`, the facade crate, `samples/ChartsDemo`, its data and scripts | by hand |
| `dock.yml` | Linux | `src/Dock`, `tests/Dock`, `samples/Dock`, `scripts/dock`, `docs/porting/dock` | push to main |
| `inking.yml` | Linux, macOS, Windows (x64 and ARM64) | `src/FerroUI.Controls.Inking`, its builders, pages, scripts and data | by hand |
| `livecharts.yml` | Linux, Windows | the LiveCharts crates, `samples/LiveChartsDemo`, its scripts and data | nightly |
| `rich-text.yml` | Linux, Windows | the oracle, `src/FerroUI.MicroCom`, its scripts and case tables | by hand |
| `winui-gallery.yml` | Linux | `samples/WinUIGallery`, the WinUI controls, theme controls and markup it shows | nightly |
| `winui-gallery-scan.yml` | Linux | `scripts/winui-gallery`, `scripts/port-status/rustscan.py`, `docs/porting/winui-gallery` | nightly |
| `capi.yml` | Linux, macOS | `src/FerroUI.CApi`, `samples/CApi`, `bindings`, `docs/c-abi.md` | nightly, push to main |
| `ferroribbon.yml` | Linux, macOS, Windows | `components/FerroRibbon` | nightly |
| `graphite-vulkan.yml` | Linux | the Graphite Vulkan sources of the Skia backend and its bindings patch | by hand |
| `stack-top.yml` | Linux | a pull request based on a branch other than main: the top part of a stack (see section 1) | |
| `build-output-label.yml` | Linux | the label `build-output-changes` (its job is skipped for any other label) | |

`editor.yml` started on pull requests that changed ferroui-base, the browser, native macOS and
Win32 platforms, Direct2D, the root manifest or the lock file until December 2026; those meet it in
its nightly run now, as for the workflows below. The browser paths whose only real-input test is
the editor's browser conformance (text input, IME composition and EditContext, the keyboard, the
accessibility mirror, and the script modules of the platform) start it on the pull request again:
the move of text input to EditContext changed none of the editor's own paths, and only the nightly
run showed that a screen reader had lost the named editing element.

`designer.yml`, `pretext.yml`, `protranslate.yml` and `macos-theme.yml` started on pull
requests that changed the framework crates under them until November 2026 (ferroui-base, the
controls, the markup, Vello, the native platform). Those crates are tested by the CI workflow
on every pull request that changes them, the Linux job builds and tests the crates of these
workflows with them, and the nightly run (or the run of the push to main) runs the workflows
themselves.

A change of the root manifest or the lock file does not start `designer.yml`, `pretext.yml`,
`protranslate.yml` or `capi.yml` on a pull request either: nearly every new crate changes those
two files. The CI workflow tests the change on the pull request, and these workflows meet it in
the nightly run or the run of the push to main.

`nightly.yml` (Windows on ARM64, Wayland under sway), `perf.yml`, `pages.yml` (a push to main),
`release.yml`, `hot-reload.yml`, `skia-vulkan-windows.yml`, `pdfium.yml` (the static PDFium
libraries of the PDF control, started by hand; external/pdfium/README.md) and the reusable `app.yml`
do not run on pull requests.

## 3. Cancelled runs

Every workflow that runs on pull requests has a concurrency group per workflow and ref with
`cancel-in-progress: true`: a new push to a pull request cancels the run of the commit before
it (`editor.yml` included, which let a run finish until December 2026; a test of
`scripts/ci/test_stack_workflows.py` keeps the rule for every pull request workflow, with
`ready_for_review` and, for the workflows of one area, the branch filter, `workflow_call` and the
gate). The nightly run of ci.yml has a group of its own, so that it and a run of a push to main do
not cancel each other; `pages.yml` and `release.yml` never cancel a running deployment.

## 4. What a few pull requests run

| Pull request | Runs |
| --- | --- |
| a draft, whatever it changes | nothing (the gate jobs are skipped too) |
| a part of a stack with a part above it | ci.yml: Changed areas, the marker check, CI result; the gate job of each area workflow it matches |
| the top part of a stack | ci.yml for the files of the whole stack; `stack-top.yml` and the area workflows of the whole stack |
| documentation alone (`docs/ci.md`) | nothing |
| Vello alone (`src/Vello/FerroUI.Vello/lib.rs`) | ci.yml: Changed areas, conventions, API gate (macOS), Linux, Windows, CI result; `vello.yml` (macOS), `browser.yml` |
| the macOS native platform (`src/FerroUI.Native`) | ci.yml: Changed areas, conventions, API gate, Linux, macOS, CI result |
| a script of the benchmarks (`scripts/perf/gate.py`) | ci.yml: Changed areas, conventions, CI result |
| the WinUI Gallery sample (`samples/WinUIGallery`) | ci.yml: Changed areas, conventions, Linux, CI result; `winui-gallery.yml` |
| ferroui-base, the lock file or a workflow of ci.yml | every job of ci.yml |

## 5. Compiler warnings

Every crate of the repository builds without compiler warnings (CONTRIBUTING.md, "No compiler
warnings"). The exceptions are the performance-sensitive warnings listed in `docs/warnings/*.md`,
which are left in the code until a run of the local performance gate shows their fix neutral. The
gate (`scripts/conventions/warnings_gate.py`, #2051) fails a job on any other warning.

**No build of its own.** The gate reads what the builds of a job already compile. Right after its
toolchain and cache steps, a job runs `.github/actions/warnings-gate` with `step: setup`. It builds
the compiler wrapper (`scripts/conventions/warnings_wrapper.rs`, the standard library alone, about a
second) and sets `RUSTC_WORKSPACE_WRAPPER` for the steps after it. Cargo then runs every
compilation of a member of the workspace through the wrapper. The wrapper hands the output of the
compiler to cargo unchanged, as it comes, and keeps a copy of its JSON diagnostics and of the files
it read. The dependencies are not members: they are neither wrapped nor rebuilt, and the cache key
does not change. The members are never in the cache, so every job compiles them and sees their
warnings. The last step of the job, `step: check` (`if: ${{ !cancelled() }}`), reads the
diagnostics of all the steps. It fails on a warning that no row of `docs/warnings` lists, with the
warning as the compiler printed it and an annotation on its line. It also keeps the report of the
job as the artifact `warnings-<job>`.

| Job | What it builds for the gate |
| --- | --- |
| `ci.yml` Linux | the workspace with `--all-targets` (libraries, binaries, tests, examples, benchmarks; the benchmarks are built, not run), ProGPU, the comparison, the FerroBoard component |
| `ci.yml` macOS | the native platform on a pull request, the whole workspace on main and at night |
| `ci.yml` Windows | the Win32 backend, the desktop stack, ProGPU, the samples |
| `ci.yml` browser | the browser catalog for `wasm32-unknown-emscripten` |
| `ci.yml` X11 | the X11, Vulkan and freedesktop crates |
| `ci.yml` conventions | the warnings of the manifests (below) |
| `browser.yml` (both jobs) | every browser site, with threads too, and the ProGPU and Vello variants |
| `ios.yml`, `android.yml` | the iOS and Android crates, samples and ProGPU variants |
| `wayland.yml` | the Wayland crate and the ProGPU benchmark |
| `ferroribbon.yml` (Linux, macOS, Windows) | the FerroRibbon component |

The check is a step of each of these jobs, so a warning fails the job. In `ci.yml` that fails
`CI result`; in the workflows of one area it fails the check of the job.

**The manifests.** Cargo reports the warnings of the manifests itself (`cargo::redundant_homepage`,
`cargo::unused_workspace_dependencies`), with any build, and the compiler never sees them. The
conventions job keeps the standard error of its cargo step and checks those warnings
(`check --cargo-stderr`).

**Clippy** is not part of this gate: its lints stay in the clippy steps, which use `-D warnings`.
Rows of clippy lints in `docs/warnings` are documentation; the gate leaves them out.

**The list of known warnings.** The gate reads the tables of `docs/warnings/*.md` whose first
column is headed `Location`, `Place`, `File` or `File:line`. In each row:

- The first cell names the place in backticks: `src/FerroUI.Base/visual.rs:2690`, from the root of
  the repository. Further lines of the same file follow as `:2701`. A path without a line stands
  for every line of the file, and `*` matches any characters. `$OUT_DIR[package]/file.rs` names a
  file that a build script of that package generates. Under a heading that names a directory or a
  package (`## tests/FerroUI.Benchmarks`, ``### `ferroui-progpu` ``), a path is taken from that
  directory.
- The column `Lint` (or `Warning`) starts with the lint in backticks, as the compiler names it:
  `dead_code`, `unused_imports`, `deprecated`, `cargo::redundant_homepage`.
- A warning is known when a row names its file and its lint, and either its line or the item the
  warning names first (`notifier` in "method `notifier` is never used"). A known warning therefore
  stays known when lines above it move.

The conventions job checks that every row can be read, that every path exists, and that every lint
is a lint of the compiler (`warnings_gate.py validate`). It also runs the tests of the gate.

**A listed warning that is gone.** `CI result` collects the reports of the five build jobs of
`ci.yml`. When all five built (a push to main, the nightly run, a run by hand), it lists the rows
that no job reported although their file was compiled: the warning was fixed, and the row should go.
These are annotations on the row; they never fail the run.

**By hand.** With the wrapper, around any cargo commands:

```sh
eval "$(python3 scripts/conventions/warnings_gate.py setup)"
cargo check --locked --all-targets -p ferroui-controls
python3 scripts/conventions/warnings_gate.py check
unset RUSTC_WORKSPACE_WRAPPER FERROUI_WARNINGS_DIR
```

Or with the JSON messages of cargo, for one command:

```sh
cargo check --locked --all-targets -p ferroui-controls --message-format=json \
  | python3 scripts/conventions/warnings_gate.py check --cargo-json -
```

The gate does not see the crates that are not members of the workspace: the patched copy of the
Skia bindings (`external/rust-skia-bindings`) and the submodule `third_party/ProGPU`. It does not
see the documentation tests either.
