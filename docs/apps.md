# Applications in repositories of their own

A FerroUI application that is larger than a sample of this repository lives in a repository of
its own (Solitaire, Ember and FerroDesign in the [FerroUI organization](https://github.com/FerroUI)).
Such a repository has FerroUI as a git submodule and reuses its build setup and its CI from this
repository, so that a new application is cheap to set up and builds exactly as the framework does:

| What | Where it comes from |
|---|---|
| The framework crates | path dependencies into the submodule (`FerroUI/src/...`) |
| Workspace dependencies and their pinned versions | `[workspace.dependencies]` of FerroUI's `Cargo.toml`, copied by `scripts/apps/sync-workspace.py` |
| Profiles (release, dist and dist-pgo, which abort on panic, release-unwind and dist-unwind, fast-release, browser with its per-package levels) | the `[profile.*]` sections of FerroUI's `Cargo.toml`, copied by the same script |
| The cargo configuration of the browser target | FerroUI's `.cargo/config.toml`, included by the application's `.cargo/config.toml` |
| Compiler cache and build-tool optimisation | FerroUI's opt-in `.cargo/compiler-cache.toml` and `.cargo/build-tools.toml` |
| The browser site | `scripts/build-browser.sh` with `FERROUI_BROWSER_WORKSPACE` |
| CI and GitHub Pages | the reusable workflow `.github/workflows/app.yml` |

## 1. Layout

```
MyApp/
  FerroUI/                     the submodule (https://github.com/wieslawsoltes/FerroUI.git)
  .cargo/config.toml           includes FerroUI/.cargo/config.toml
  .github/workflows/ci.yml     calls FerroUI's app.yml
  Cargo.toml                   the workspace, with the FerroUI blocks
  Cargo.lock                   committed (CI builds with --locked)
  src/... or MyApp/...         the crates of the application
  MyApp.Browser/               the browser host: a binary package with wwwroot/
  README.md, LICENSE, NOTICE.md
```

The submodule must be at `FerroUI/`: the browser job of the reusable workflow uses the browser
toolchain action of the submodule at that path, and the conventions job leaves that directory out.

```
git submodule add https://github.com/wieslawsoltes/FerroUI.git FerroUI
```

## 2. The workspace manifest

The application's root `Cargo.toml` is a workspace of its own. Cargo takes neither profiles nor
workspace dependencies from another workspace, so FerroUI's are copied into it, between markers,
by `scripts/apps/sync-workspace.py`. The script writes the blocks when they are missing; the CI of
the application fails when they differ from the pinned submodule
(`sync-workspace.py --check`). Nothing in the blocks is edited by hand.

```toml
[workspace]
resolver = "2"
members = ["MyApp", "MyApp.Desktop", "MyApp.Browser"]
exclude = ["FerroUI"]

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.101"
license = "MIT"
repository = "https://github.com/FerroUI/MyApp"

[workspace.dependencies]
# >>> FerroUI workspace dependencies (written by FerroUI/scripts/apps/sync-workspace.py ...)
# <<< FerroUI workspace dependencies
# The dependencies of the application itself follow the block.
serde = { version = "1", features = ["derive"] }

# >>> FerroUI profiles (written by FerroUI/scripts/apps/sync-workspace.py ...)
# <<< FerroUI profiles
```

`exclude = ["FerroUI"]` is required: cargo makes every path dependency below the workspace root a
member of the workspace, and the framework crates belong to FerroUI's workspace.

```
python3 FerroUI/scripts/apps/sync-workspace.py           # write the blocks
python3 FerroUI/scripts/apps/sync-workspace.py --check   # what CI runs
```

- **Dependencies.** The block is FerroUI's `[workspace.dependencies]` with every `path` made
  relative to the application (`FerroUI/src/FerroUI.Base`). The crates of the application state
  `ferroui-base = { workspace = true }`, exactly as the samples of this repository do, and take
  third-party crates that FerroUI pins (for example `wasm-bindgen`, whose command-line tool the
  browser toolchain installs at that exact version) from the same block. Samples-only helper crates
  of this repository (`FerroUI/samples/SampleSupport`, `SampleBuild`, `SampleTesting`) are path
  dependencies.
- **Profiles.** `release` (thin LTO, `trim-paths = "object"`), `fast-release` (for running locally),
  `dist` (what is shipped and measured: `opt-level = "s"` base with hot core, rendering, text,
  SIMD, and XAML-startup crates explicitly pinned to `opt-level = 3`, hot `FerroUI.Controls`
  layout/render/lifecycle methods annotated with `#[optimize(speed)]`, and cold theme, dialog,
  Linux D-Bus/loader, and on-demand auxiliary crates at `opt-level = "z"`; docs/binary-size.md,
  sections 4.14, 4.45, and 4.46),
  `dist-pgo` (hybrid thin-LTO + LLVM IRPGO profile with the same three-tier `s` / `3` / `z`
  layout and parallel codegen; docs/binary-size.md, section 4.37) and
  `browser` (size-optimised, with the per-package optimisation levels of the framework's hot
  crates; docs/porting/browser-platform.md, section 18), with `release-unwind`, `dist-unwind` and
  `browser-unwind` (for a browser module that links code which throws exceptions; the input
  `browser-unwind` of the application workflow builds with it).
  Cargo reads profiles only from the root manifest of the workspace it builds, so these settings
  reach the application through the block alone: without it a `dist` build of the application is
  its own profile (or none), with every crate at the level it states and unwinding on panic.
  (Compiled XAML functions and regenerated theme crates carry `#[optimize(size)]` directly in the
  generated Rust source, so applications get `-Oz` on compiled markup even outside FerroUI's
  profiles.)
  Cargo warns about a per-package override whose package the application does not use (for
  example the Vello crates); the warning is harmless. An application outside such a repository
  (from crates.io or a git dependency) copies the sections by hand (docs/binary-size.md,
  section 6).
- **Lock file.** Start `Cargo.lock` from FerroUI's, so that the application resolves the same
  versions the framework is tested with, then let cargo prune and complete it:

  ```
  cp FerroUI/Cargo.lock Cargo.lock
  cargo metadata --format-version 1 > /dev/null
  ```

### Theme trimming in an application without markup

An application whose markup is compiled gets its themes trimmed by its build: the build writes the
table of the units of each theme the documents construct, and only those units, with the controls
their templates name, are linked (docs/xaml-themes.md, section 3). An application whose interface
is Rust code (the builders, `rsx!` or the components of `ferroui-view`, or code that constructs
controls) has no document that constructs the theme, so it states the theme and constructs it from
the table:

```rust
// build.rs
fn main() {
    ferroui_build::Build::from_env().type_system(ferroui_build::TypeSystem::Model).theme("WinUITheme").run();
}
```

```rust
// main.rs
ferroui_markup_xaml::include_compiled_xaml!();
use compiled_markup::THEME_PARTS_FERROUI_THEMES_WINUI_WINUITHEME as THEME_PARTS;

let theme = ferroui_themes_winui::WinUITheme::with_parts(None, THEME_PARTS);
```

The build reads the sources of the crate for the roots (the classes the code names and the
builders it calls) and keeps their units; `samples/HelloWorld.Builders` is the smallest example.
`WinUITheme::new()` is every unit of the theme: every control, the dialogs (0.44 MB of a production
browser application, with the font of the About dialog) and the media controls (0.16 MB). A
production browser application kept 97 of 178 units this way. A control the code reaches only
through a string or a name the build cannot see is stated in
`[package.metadata.ferroui] theme-roots = ["..."]`; a debug build logs a lookup of a control
theme that was trimmed.

The styles of a control library are constructed the same way, with the typed constructor of the
library's theme, not by loading the document by its URI after the library's `register_types()`:
the loader table that `register_types()` registers names the build function of every public
document of the library and links all of them.

```rust
styles.add(ferroui_controls_color_picker::ColorPickerFluentTheme::new().as_style());
styles.add(ferroui_controls_treedatagrid::TreeDataGridFluentTheme::new().as_style());
```

An application that loads its own markup with the run-time loader, and so needs the classes of the
colour picker registered by name, registers them with `ferroui_controls_color_picker::register_classes()`
instead of `register_types()` (the gallery's ColorPicker page, `samples/WinUIGallery`).

## 3. Cargo configuration

`.cargo/config.toml` of the application includes FerroUI's (the link settings of the
`wasm32-unknown-emscripten` target):

```toml
include = ["../FerroUI/.cargo/config.toml"]
```

`include` needs a recent cargo: the version the browser toolchain is pinned to
(`scripts/browser/setup.sh`) reads it, older versions ignore the key (which matters only for the
browser target). `scripts/build-browser.sh` sees the include and does not pass the file
a second time; without it, the script passes the file with `--config`.

The opt-in files of FerroUI work for the application as they do here
(docs/build-performance-profile-tuning.md):

```
cargo --config FerroUI/.cargo/compiler-cache.toml build --locked   # sccache as rustc wrapper
cargo --config FerroUI/.cargo/build-tools.toml build --locked      # optimised source scanner
```

For day-to-day multi-worktree development, `cargo-ferro` (`FerroUI/src/tools/cargo-ferro`, zero
external dependencies) configures worktree-safe `SCCACHE_BASEDIRS`, split incremental compilation
(framework crates cached via `sccache`, app crates compiled incrementally), environment diagnostics
(`cargo ferro doctor`), and multi-target feature-coherence checks (`cargo ferro coherence`).

### Optional theme and Skia features

When an application does not use built-in dialogs, video/camera media controls, or every GPU interop
backend, it can disable default features on the theme and Skia crates to shrink both compile time
and its dependency graph:

```toml
ferroui-themes-winui = { version = "...", default-features = false }                 # opt back into ["dialogs", "media-controls"] as needed
ferroui-themes-fluent = { version = "...", default-features = false }                # opt back into ["dialogs"] as needed
ferroui-skia = { version = "...", default-features = false, features = ["metal"] }     # choose from ["opengl", "metal", "vulkan-interop"]
```

### The export trie of an executable

On macOS and iOS, outside the dev profile, `ferroui_build::Build` links the binary targets of the
package with `-Wl,-no_exported_symbols` (#1049). A `cdylib` or `staticlib` keeps its exports.

- An application without `Build` gets the same with a one-line `build.rs` and `ferroui-build` in
  its `[build-dependencies]`:

  ```rust
  fn main() {
      ferroui_build::strip_executable_exports();
  }
  ```

- An application whose plug-ins resolve names from the executable (`-bundle_loader`, a flat
  namespace, `dlsym(RTLD_DEFAULT, ..)` on its own names) keeps the trie:

  ```toml
  [package.metadata.ferroui]
  executable-exports = true
  ```

Without the trie, `dladdr` finds no name in the executable, so a crash report of a `dist` build is
symbolicated with its dSYM.

### Compiler and LLVM size-trimming options for `dist`

Applications that ship with `--profile dist` can combine three compiler/toolchain options documented
in [docs/binary-size.md](binary-size.md#435-compiler-driven-oop-generics-and-roots-trimming):

- **ARM64 LLVM Machine Outliner (pure stable Rust, full compatibility):**
  `RUSTFLAGS="-C llvm-args=-enable-machine-outliner=always" cargo build --profile dist`
  (about 19.5 % smaller stripped macOS ARM64 binaries, neutral startup, lower peak RSS).
- **Linux x86_64 LLD `DT_RELR` + `ONE_BODY` + `--icf=safe` (+ optional Machine Outliner, glibc >= 2.36):**
  `RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=-Wl,-z,pack-relative-relocs -C link-arg=-Wl,--icf=safe -C llvm-args=-enable-global-merge-func" cargo build --profile dist`
  compresses `.rela.dyn` by 98 %+ with zero hot-path overhead (`hello-world`: `-1.30 MB` / `-6.6 %`;
  adding `-C llvm-args=-enable-machine-outliner=always` on LLVM 23+ reaches `-1.62 MB` on Skia
  `hello-world`, `14.70 MB` on pure-Rust `vello` CPU `hello-world`, and `-9.56 MB` / `64.28 MB` on
  `control-catalog-desktop`; [docs/binary-size.md](binary-size.md#446-round-2-linux-vs-macos-gap-dead-codededup-cuts-inverted-dist-profile-and-linux-dt_relrllvm-23-recipes-2026-12-30)).
- **Compiled-only reflection stripping (pure stable Rust, no runtime string reflection):**
  add `--cfg ferroui_no_reflection` in `RUSTFLAGS` (about 8.0 % smaller on its own, or 25.2 %
  combined with the ARM64 Machine Outliner).
- **LLVM New Pass Manager LTO plugin (`FerroUI/tools/ferroui-llvm-pass`):**
  run `FerroUI/scripts/ferroui-llvm-trim.py` on stable Rust to perform whole-program
  constant-parameterized generic merging (`ferroui-merge-similar`) and dead OOP root trimming
  (`ferroui-oop-trim`), reaching up to 30.0 % smaller stripped binaries and 35.1 % smaller `__text`.
  Pass `--pgo-profile <full.profdata>` to protect hot functions from merging, mark zero-count cold
  local functions `minsize` + `cold`, and emit exact post-pass symbol order files.
- **LLVM IRPGO + hybrid thin-LTO (`--profile dist-pgo`) and startup symbol ordering:**
  run `FerroUI/scripts/perf/pgo_build.py --profile dist-pgo` for three-stage profile-guided
  compilation (`-10.7 %` to `-13.4 %` `__text` at `3x–8x` faster build time than fat-LTO `dist`;
  `--crate-census <full.profdata>` ranks cold crates for `opt-level = "z"`), and combine with
  `FerroUI/scripts/perf/gen_order_file.py` to hash-map two-tier startup profiles into linker symbol
  order files (`-Wl,-order_file`, `-Wl,--symbol-ordering-file`, or `/ORDER:@`).

### The Graphite Metal ownership fix

On macOS FerroUI draws with Skia's Graphite on Metal, and the Skia that `skia-bindings` 0.153.3
publishes leaks the shader functions and descriptors of every Metal pipeline it makes (#622;
`docs/media/MACOS-VERIFICATION.md`, "Graphite dependency ownership"). The FerroUI repository fixes
it with a patched copy of the binding (`external/rust-skia-bindings`, `FERROUI-PATCH.md`), which
builds Skia from source with the fix on macOS, chosen by a `[patch.crates-io]` of its root
manifest. Cargo applies a patch only in the workspace that declares it:

- **An application with FerroUI as a submodule** gets it from `sync-workspace.py`, which copies the
  `[patch.*]` sections of FerroUI's manifest into the settings block, with the path made relative
  to the application (`FerroUI/external/rust-skia-bindings`). Nothing else is needed.
- **An application built from the published crates** has to declare the patch itself, until a
  released `skia-bindings` carries the fix. The binding of the FerroUI release the application
  uses is the one to take. Each release has it as a file of its GitHub release,
  `skia-bindings-0.153.3-ferroui-<version>.tar.gz`, with a `.sha256` file beside it: check the
  SHA-256, unpack it into `third_party/` (it unpacks as `skia-bindings/`), and name it in the root
  manifest:

  ```toml
  [patch.crates-io]
  skia-bindings = { path = "third_party/skia-bindings" }
  ```

  The build of the binding on macOS then needs what a source build of Skia needs (the command-line
  tools of Xcode, Python and Ninja, and the network the first time, for Skia's sources).

**How a build tells.** The patched binding passes `graphite_metal_ownership=fixed` to the crates
that depend on it, and `ferroui-skia` is built knowing it. Without it, the build of
`ferroui-skia` warns (cargo shows the warnings of path dependencies only), the platform logs a
warning when it makes its first Graphite context (area `Visual`), and
`ferroui_skia::graphite_metal_ownership_fixed()` answers `Some(false)` (`None` where the build has
no Graphite on Metal), which a test of the application can assert.

**iOS.** The patched binding applies the fix to builds for macOS (`darwin`) only; a build for iOS
takes Skia's published archive, with or without the patch, and its pipelines leak as well
(`graphite_metal_ownership_fixed()` says `Some(false)` there).

## 4. Conventions

The rules of the port hold in the application as well, and its CI checks them:

- The name of the upstream framework appears only in `docs/`, `scripts/` and `NOTICE.md` files.
- Thread-local variables are declared with `ferroui_base::ferro_thread_local!`, never with
  `thread_local!` (docs/porting/android-platform.md, section 5.1).
- Every cargo command of CI runs with `--locked`.
- Application code uses Rust and std types (`Duration`, std collections, `Result` with `...Error` types, futures, `Drop`/RAII), while the FerroUI APIs it calls keep their .NET-like names (docs/porting/PORTING-GUIDE.md, "API shape: .NET names, Rust types").
- `NOTICE.md` keeps the license and copyright of the work the application is derived from; the
  application itself is MIT (`LICENSE`).

## 5. The browser host

The browser host is a binary package with a `wwwroot/` directory next to its manifest, like
`samples/ControlCatalog.Browser` and the hosts in the application repositories: a `#[wasm_bindgen]`
entry point that starts the application with `start_browser_app`, and a host page whose script
loads the module through `ferroui-loader.js` and calls the entry point. The site is built with the
script of the submodule:

```
source ~/browser-tools/env.sh     # the pinned toolchain (FerroUI/scripts/browser/setup.sh)
FERROUI_BROWSER_WORKSPACE=$PWD FerroUI/scripts/build-browser.sh my-app-browser
```

An external Cargo workspace can use the same binary name as a bundled FerroUI browser example. The build selects the binary from the external workspace.

The site is written to `target/browser/my-app-browser`; serve that directory with any static web
server. `node FerroUI/scripts/apps/smoke-site.mjs target/browser/my-app-browser` runs the smoke test of
CI against it (Chrome is found on the system, or set `CHROME`).

### Asset files of the site instead of data of the module

The rules for what an application and its libraries put in a browser module are in
docs/binary-size.md, section 10 (embedded data, typed theme constructors, no system features on
`wasm32`, no duplicate crate versions).


Large assets a browser module does not need inside it can be files of the site. A crate whose build
writes asset files to `$OUT_DIR/browser-site/assets/<assembly>/` with an asset list
`assets/<assembly>.json` that says `"loader": true` leaves them out of the module;
`build-browser.sh` names them in the host page (`<meta name="ferroui-assets">`), and
`ferroui-loader.js` fetches them while the module downloads and registers them with the asset loader
of the module (its export `ferrouiRegisterAsset`) before `createRuntime` resolves, so before the
application starts. The host page must load the module through `ferroui-loader.js`.

The Inter fonts do this with the feature `separate-assets` of `ferroui-fonts-inter` (a build for
the browser only; desktop and mobile builds keep them embedded). Its default feature `all-weights`
adds Thin and Light to the four standard weights; an application that names neither turns the
default features off:

```toml
# The browser host
ferroui-fonts-inter = { version = "...", default-features = false, features = ["separate-assets"] }
```

The six faces are 1.88 MB of the module (0.93 MB with gzip); the two light weights are 0.62 MB of
it. The ControlCatalog site uses `separate-assets` (#1549, item 1).

### Android and iOS hosts

FerroUI's packaging scripts build an application of another workspace in the same way:

```
FERROUI_ANDROID_WORKSPACE=$PWD FerroUI/scripts/android/apk.sh package --package my-app-android \
    --label "My App" --application-id org.example.myapp --permission android.permission.INTERNET
FERROUI_IOS_WORKSPACE=$PWD FerroUI/scripts/ios/bundle.sh --package my-app-ios --bin my-app-ios \
    --name "My App" --bundle-id org.example.myapp
```

The Android host is a `cdylib` package (its library is the package name with `-` as `_`), the iOS
host a binary; the prerequisites are those of the FerroUI scripts (the SDK and NDK of
`scripts/android/env.sh`, Xcode). CI builds them with the inputs `android` and `ios` (section 6).

## 6. CI and GitHub Pages

The application's only workflow calls the reusable workflow of this repository:

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: ci-${{ github.ref }}
  cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}

jobs:
  app:
    uses: wieslawsoltes/FerroUI/.github/workflows/app.yml@main
    with:
      test: |
        -p my-app
      check: |
        -p my-app-desktop
      browser-package: my-app-browser
```

All jobs run on `ubuntu-latest`, except the iOS bundle (`macos-15`):

| Job | What it does |
|---|---|
| Conventions | the upstream name, `ferro_thread_local!`, the FerroUI blocks of `Cargo.toml` against the submodule |
| Build and test | the stable toolchain, the Rust build cache (saved by runs of main only), mold as linker, the system packages for fonts and an X server; each line of `check` is a `cargo check --locked`, each line of `test` a `cargo test --locked` under `xvfb-run`, then `script` |
| Browser site | the pinned browser toolchain (FerroUI's `browser-toolchain` action), `build-browser.sh` with `FERROUI_BROWSER_WORKSPACE`, then `browser-script` (with `SITE`), a smoke run of the site in headless Chrome (`scripts/apps/smoke-site.mjs`: it fails on a failed request, a 4xx or 5xx response, an error the page logs or throws, or a view that does not draw; its screenshot is the artifact `site-screenshot`), the module sizes and the Pages artifact |
| Browser tests | one job per line of `browser-tests`, in parallel, after the site is built: the site of the Pages artifact is unpacked into `SITE`, `browser-tests-setup` runs (by default `npm ci` and the Chromium of Playwright), then the line |
| Android package | the NDK, build tools and platform pinned in `scripts/android/env.sh`, `apk.sh package` with the arguments of `android` and `FERROUI_ANDROID_WORKSPACE`; the APK is the artifact `android-apk` |
| iOS bundle | `bundle.sh` with the arguments of `ios` and `FERROUI_IOS_WORKSPACE` for the simulator, the bundle checked with `plutil` and `codesign`; the zipped bundle is the artifact `ios-app` |
| Deploy to GitHub Pages | runs of main only, after the other jobs passed |

Inputs: `test`, `check`, `apt-packages` (extra Ubuntu packages), `script`, `browser-package`,
`browser-features`, `browser-brotli` (default `false`, below), `browser-script`, `smoke` (default `true`), `smoke-ignore` (regular expressions,
one per line, of smoke errors to leave out), `browser-tests`, `browser-tests-pull-request` (the
lines for pull requests when they differ, for example fewer of the slow ones) and `browser-tests-setup`, `android` and
`ios` (the arguments of the packaging scripts; empty: no package), `pages` (default `true`),
`size-report` (default `false`: what the module of the site is made of, see below),
`feature-coherence` (optional newline-separated `NAME=PKG[,PKG...]` groups verified in the
conventions job by `FerroUI/scripts/ci/check_feature_coherence.py`), `sccache` (default `false`:
use worktree-safe sccache in the test job), `min-free-gb` (default `0`: prune `CARGO_TARGET_DIR`
once at job start when free disk space drops below this GiB threshold), `wasm-cache` (default
`false`: cache the built browser site under a SHA-256 fingerprint of build inputs and FerroUI
revision, verified against a per-file SHA-256 manifest before skipping `build-browser.sh`), and
`wasm-cache-exclude` (extra newline-separated globs excluded from `wasm-cache` fingerprinting,
such as `server/**` or `tests/**`). The actions are pinned by commit, as in the workflows of this
repository.

Custom workflows (for example self-hosted runner pipelines or multi-job desktop matrices) can also
call the composite action `wieslawsoltes/FerroUI/.github/actions/setup-ferro@main` (or
`./FerroUI/.github/actions/setup-ferro`) with `target: test | desktop | web`, optional
`sccache: "true"`, `isolate-target-dir: "true"` (per-runner `CARGO_TARGET_DIR`), `min-free-gb`, and
`install-cargo-ferro: "true"`.

What the WebAssembly module is made of: with `size-report: true` the browser job links the
browser package a second time with the names of its functions and a link map, and
`scripts/browser/wasm-size-report.py` writes the code by crate and by generic family (with what
each row saves with gzip) and the largest functions into the summary of the run; the named module,
the map and the report are the artifact `size-report`. The published site is the one built
without names. An application turns it on for a run by hand with an input of its own:

```yaml
on:
  workflow_dispatch:
    inputs:
      size-report:
        type: boolean
        default: false

jobs:
  app:
    uses: wieslawsoltes/FerroUI/.github/workflows/app.yml@main
    with:
      browser-package: my-app-browser
      size-report: ${{ inputs.size-report || false }}
```

and `gh workflow run ci.yml -f size-report=true`.

GitHub Pages is enabled once, with GitHub Actions as its source:

```
gh api -X POST repos/FerroUI/MyApp/pages -f build_type=workflow
```

The site is then published at `https://ferroui.com/MyApp/` (the custom domain of the
organization Pages site) by every push to main.

### Brotli for GitHub Pages

GitHub Pages compresses the WebAssembly module with gzip only. With `browser-brotli: true` the
browser job builds the site with `build-browser.sh --brotli`: the module is published as
`<module>.wasm.br` (brotli 11, about a third smaller on the wire than gzip) and the loader of the
page decodes it while it downloads, with the browser's own brotli `DecompressionStream` where there
is one and a small decoder module of the site otherwise. A later visit compiles the decoded module
kept in Cache Storage and downloads nothing. How it works and what it was measured at:
docs/porting/browser-platform.md, section 24.

```yaml
jobs:
  app:
    uses: wieslawsoltes/FerroUI/.github/workflows/app.yml@main
    with:
      browser-package: my-app-browser
      browser-brotli: true
```

When to turn it on:

- **A host that compresses with gzip only** (GitHub Pages, a plain static server): turn it on for a
  module of several megabytes. For the ControlCatalog (42.51 MB raw) it sent 5.07 MB less and gave
  the first frame of a first visit 4 s earlier at 10 Mbit/s, 1 s at 50 Mbit/s and 0.55 s at 200
  Mbit/s; only on a connection faster than about 200 Mbit/s with a slow processor is it up to
  0.2 s later, and later visits are as fast or faster (section 24). A small module gains little.
- **A host that negotiates brotli itself** (`Content-Encoding: br`: Cloudflare Pages, Netlify, most
  CDNs): leave it off and serve the plain `.wasm`. The host sends the same bytes, the browser
  decodes them as it downloads, and nothing has to be kept in Cache Storage.
- **The host page must load the module through `ferroui-loader.js`** (`loadModule`, or
  `withSiteModule(createRuntime, "./my-app.js")` for a page that imports the script of the module
  itself); the packaging refuses a site whose page does neither. Application `main.js` files that
  use `loadModule` need no change.

Locally: `FERROUI_BROWSER_WORKSPACE=$PWD FerroUI/scripts/build-browser.sh my-app-browser --brotli`
(`--brotli-quality <1..11>`, `--keep-raw-wasm` to keep the plain module as a fallback and for
measuring both). The decoder is built from the FerroUI submodule for `wasm32-unknown-unknown`, which
`FerroUI/scripts/browser/setup.sh` adds to the pinned toolchain. `module-sizes.mjs` reports the bytes
on the wire.

## 7. Updating FerroUI

```
git -C FerroUI fetch origin && git -C FerroUI checkout origin/main
python3 FerroUI/scripts/apps/sync-workspace.py
cargo metadata --format-version 1 > /dev/null     # updates Cargo.lock for the new framework
git add FerroUI Cargo.toml Cargo.lock && git commit
```

An application may pin the submodule to a branch of a pull request of FerroUI while it needs a
change that is not merged yet, and moves back to main when the pull request is merged.
