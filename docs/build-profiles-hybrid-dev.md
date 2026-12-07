# Hybrid development build profile (`fast-dev`)

Applications that consume FerroUI and third-party libraries as crates often want the same
split a .NET developer gets from Release NuGet packages paired with a Debug application:
the framework and its dependencies compiled optimised and compact, and the application's own
crates compiled unoptimised with full debug information, incremental compilation, and fast
edit-compile-link loops.

FerroUI provides two stock-Cargo settings for this workflow:

- **`[profile.fast-dev]`** in the root `Cargo.toml` (`cargo run --profile fast-dev`,
  `cargo test --profile fast-dev`), synced automatically to submodule applications by
  `scripts/apps/sync-workspace.py` and copyable into crates.io/git applications.
- **`.cargo/fast-dev.toml`**, an opt-in Cargo configuration file that applies the same
  dependency overrides to the default `dev` profile (and `test`, which inherits `dev`) via
  `cargo --config` or `.cargo/config.toml` `include = [...]`.

Neither setting changes FerroUI's default `dev`, `release`, `dist` or `browser` profiles.

## 1. Decision and profile ladder

| Profile | Command | App crates | Dependencies (FerroUI + crates.io) | Use it for |
| --- | --- | --- | --- | --- |
| `dev` | `cargo run` | `opt-level = 0`, full debug, incremental, unwind | `opt-level = 0`, full debug, unwind | Fast cold builds, stepping into framework code by default |
| `fast-dev` | `cargo run --profile fast-dev` | `opt-level = 0`, full debug, incremental, `debug-assertions`, overflow checks, unwind | `opt-level = 3` (themes and cold crates `"z"`), `debug = false`, `overflow-checks = false`, `incremental = false`, `debug-assertions = true` | Everyday app development: 3.3× faster app rebuilds, 90% smaller `target/`, near-release UI speed, full app debugger support, hot reload intact |
| `fast-release` | `cargo run --profile fast-release` | `opt-level = 3`, no debug, no LTO, unwind | `opt-level = 3`, no debug, no LTO, unwind | Running fully optimised application + framework code locally |
| `release` | `cargo build --release` | `opt-level = 3`, thin LTO, abort | `opt-level = 3`, thin LTO, abort | Benchmarks and unstripped release builds |
| `dist` | `cargo build --profile dist` | `opt-level = 3`, fat LTO, `codegen-units = 1`, stripped, abort | `opt-level = 3` (themes and cold crates `"z"`), fat LTO, `codegen-units = 1`, stripped, abort | The executable you ship |

## 2. Analysis: the .NET NuGet analogy vs Rust/Cargo reality

### Where the analogy holds

- **Edit-compile-link loop:** Once dependencies are built, editing your application crate
  recompiles only your workspace crate (`opt-level = 0`, `incremental = true`, `debug = 2`)
  and links against compact, debug-info-free, optimised dependency `.rlib`s. In the
  measured consumer application below, median app-only rebuild time dropped from
  **10.25 s** (`dev`) to **3.06 s** (`fast-dev`) — **3.3× faster than `dev`**, **5.0× faster
  than `fast-release`**, **29× faster than `release`**, and **69× faster than `dist`**.
- **Disk usage and binary size:** Stock `dev` emits full DWARF/PDB debug info for every
  dependency and enables incremental compilation for external path dependencies (such as a
  `FerroUI/` git submodule). That wrote **13.54 GB** to `target/` (`6.67 GB` of `deps/`
  plus `6.19 GB` of `incremental/`) and produced a **227.1 MB** executable for a minimal
  `HelloWorld.Builders` consumer. `fast-dev` reduced `target/` to **1.41 GB (-89.6%)**,
  `incremental/` to **55.9 MB** (the application crate only), and the executable to
  **38.1 MB (-83.2%)**.
- **UI runtime speed while debugging:** Layout, styling, theme construction, and rendering
  (Vello/Skia/HarfBuzz) run at release-level speed while your own code stays unoptimised
  and step-debuggable. WinUI theme construction dropped from **25.68 ms** (`dev`) to
  **2.36 ms** (`fast-dev`), matching `dist` (**2.22 ms**).

### Where Rust/Cargo diverges from Release NuGet packages

1. **First (cold) build is slower, not faster.** NuGet distributes precompiled Release DLLs;
   Cargo compiles crates from source. Optimising every dependency adds LLVM optimisation
   work on the first build (**1,462.6 s** vs **677.7 s** for stock `dev` uncached). Furthermore,
   Cargo's override precedence places `[profile.<name>.package."*"]` **above**
   `[profile.<name>.build-override]`, so `package."*"` also compiles non-workspace build
   dependencies and proc-macros (`ferroui-build`, `ferroui-build-scan`,
   `ferroui-markup-xaml-loader`, host `ferroui-base`, `syn`, `proc-macro2`, `quote`) at the
   dependency optimisation level. That slows the initial cold build (the host build-tool
   graph must finish optimising before `build.rs` runs), then speeds up repeated XAML scans
   and compilation on every subsequent rebuild (~4×+ faster, see
   [Scanner profile tuning](build-performance-profile-tuning.md)). Amortise the cold build
   by keeping `target/fast-dev/` warm or pairing `fast-dev` with `sccache` (section 6). If
   you only want faster cold builds and smaller disk usage without runtime optimisation
   (for example in short-lived CI), stripping debug info and incremental caches from
   dependencies while keeping `opt-level = 0` (`dev-nodebug` below) cut cold build time by
   **21.7%** (`677.7 s → 530.7 s`) and `target/` by **84.7%** (`13.54 GB → 2.08 GB`).

2. **Dependencies cannot literally use the `dist` profile.** Empirical verification on
   Cargo 1.90.0 establishes six concrete limits:
   - **`lto` is forbidden in `package` overrides** (`lto may not be specified in a package
     profile`). LTO is link-wide across the final executable; enabling thin or fat LTO at
     the profile root makes every app edit take **89.2 s** (`release`) or **210.1 s**
     (`dist`).
   - **`panic` is forbidden in `package` overrides** (`panic may not be specified in a
     package profile`). A single panic strategy applies to the entire graph, and
     development builds (`cargo test`, hot reload, the Designer, previewer and DevTools)
     require `panic = "unwind"`.
   - **`codegen-units = 1` on `package."*"` is counterproductive for development.** It
     serialises LLVM codegen for every dependency crate onto one thread, lengthening cold
     builds with no incremental benefit. Leaving the default (16 CGUs when `incremental =
     false`) preserves parallel codegen.
   - **`strip = "symbols"` on `package."*"` is superseded by `debug = false`.** Setting
     `debug = false` stops `rustc` from generating DWARF debug sections in the first place
     and automatically passes `-C strip=debuginfo` for dependencies, while keeping symbols
     and full debug info in your application crate.
   - **`debug-assertions = false` on `package."*"` breaks FerroUI's development features.**
     FerroUI gates `ferroui-hot-reload` (`#![cfg(debug_assertions)]`), `ferroui-hot-patch`,
     184 hot-reload hooks in `ferroui-base` and `src/Markup`, component inspector hooks in
     `ferroui-view`, preview/runtime hooks in `ferroui-designer`, and trimmed-theme
     missing-key diagnostics in `ferroui-themes-*` on `cfg(debug_assertions)`. Setting
     `debug-assertions = false` in `package."*"` while the application crate keeps
     `debug-assertions = true` causes compilation failures in apps that use hot reload
     (`error[E0412]: cannot find type HotReloadSession in crate ferroui_hot_reload`) and
     silently turns off inspector and theme-trimming diagnostics. Leaving
     `debug-assertions` inherited (`true` from `dev`) keeps all of them working at
     virtually identical rebuild speed, size and runtime (`38.1 MB` vs `31.3 MB`, `3.06 s`
     vs `3.58 s` incremental edit, `2.36 ms` vs `2.81 ms` theme init).
   - **Generic monomorphisations live in the caller.** Generic FerroUI functions instantiated
     by application code (such as `ferroui-view` builders and signals) are code-generated in
     the application crate at `opt-level = 0`, which keeps incremental compilation of your
     app fast, while non-generic framework code (controls, layout, styling, themes,
     renderers) runs from the optimised dependency `.rlib`s.

3. **Workspace-member scope.** Cargo applies `package."*"` only to crates **outside** the
   current workspace: crates.io dependencies, git dependencies, and external path
   dependencies (including a `FerroUI/` git submodule excluded via `exclude = ["FerroUI"]`,
   see [Applications in repositories of their own](apps.md)). Inside the FerroUI repository
   itself, all `ferroui-*` crates are workspace members, so `fast-dev` optimises only
   third-party crates.io dependencies there.

## 3. Measured impact

### Method

Measurements ran on macOS ARM64 (11 CPUs) with Rust/Cargo 1.90.0, `RUSTC_WRAPPER` unset
(no compiler cache), `--offline`, and a freshly emptied `CARGO_TARGET_DIR` for each profile.
The workload is a standalone external consumer workspace (matching both crates.io/git
consumers and submodule apps with `exclude = ["FerroUI"]`) modeled on
`samples/HelloWorld.Builders`: `ferroui-base`, `ferroui-view` (`desktop-platform`, `vello`),
`ferroui-themes-winui`, `ferroui-markup-xaml`, and `ferroui-build` (`TypeSystem::Model`
with WinUI theme trimming).

- **Cold build:** wall time for a complete build into an empty target directory.
- **Incremental app edit:** median of 3 builds after editing a constant in the application's
  `src/lib.rs` (changing the crate compiled into the binary, exercising compile + relink).
- **Theme init / UI build:** median of 5 in-process runs constructing
  `WinUITheme::with_parts` and building 1,000 `ferroui-view` elements (20 × 50 rows).

### Results

| Profile | Cold build | Incr. app edit (median) | Binary | `target/` total | `deps/` | `incremental/` | Theme init | UI build (1k) | Hot reload (`cfg(debug_assertions)`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `dev` (stock) | 677.7 s | 10.25 s | 227.1 MB | 13,536.9 MB | 6,668.2 MB | 6,191.0 MB | 25.68 ms | 3.73 ms | Works |
| `dev-nodebug` (`opt=0, debug=false, incr=false` on deps) | **530.7 s** (-21.7%) | 10.08 s | 130.3 MB | 2,075.9 MB (-84.7%) | 1,484.2 MB | 48.6 MB | 20.42 ms | 4.79 ms | Works |
| `dev-opt1` (`opt=1, debug=false, incr=false` on deps) | 1,253.8 s (+85%) | 4.56 s (-55.5%) | 42.2 MB | 1,457.8 MB (-89.2%) | 1,104.1 MB | 63.6 MB | 2.81 ms | 1.70 ms | Works |
| `dev-opt2` (`opt=2, debug=false, ovf=false, incr=false`, themes `"z"`) | 1,788.8 s (+164%) | 4.36 s (-57.5%) | 37.5 MB | 1,399.7 MB (-89.7%) | 1,075.9 MB | 55.9 MB | 4.02 ms | 2.82 ms | Works |
| **`fast-dev`** (`opt=3, debug=false, ovf=false, incr=false`, themes `"z"`, `dbg_assert=true`) | 1,462.6 s (+116%) | **3.06 s (-70.1%)** | **38.1 MB** | **1,412.0 MB (-89.6%)** | 1,080.9 MB | **55.9 MB** | **2.36 ms** | 1.96 ms | **Works** |
| `dev-distlike` (same as `fast-dev` + `debug-assertions=false`) | 1,392.1 s (+105%) | 3.58 s (-65.1%) | 31.3 MB | 1,347.2 MB (-90.0%) | 1,051.9 MB | 52.2 MB | 2.81 ms | 1.92 ms | **Fails to compile** |
| `fast-release` (all `opt=3`, no LTO, unwind, no app debuginfo) | 818.5 s | 15.14 s (+48%) | 28.8 MB | 1,540.5 MB | 1,136.3 MB | 0.0 MB | 2.10 ms | 0.78 ms | Off |
| `release` (thin LTO, abort) | 584.3 s | 89.18 s (8.7× slower) | 20.8 MB | 1,642.4 MB | 1,245.4 MB | 0.0 MB | 2.36 ms | 0.87 ms | Off |
| `dist` (fat LTO, `cgu=1`, stripped, abort, themes `"z"`) | 954.0 s | 210.05 s (20.5× slower) | 11.9 MB | 1,471.3 MB | 1,163.0 MB | 0.0 MB | 2.22 ms | 0.74 ms | Off |

Key takeaways from the table:

- **`fast-dev` is the fastest edit-compile-run loop measured** (**3.06 s** median vs **10.25 s**
  in `dev` and **15.14 s** in `fast-release`), while keeping full debug info, incremental
  compilation, and hot reload in the application crate.
- **Why `dev-opt2`/`fast-dev` cold builds exceeded `release`:** Cargo's `package."*"`
  overrides `build-override`, compiling `ferroui-build`, `ferroui-markup-xaml-loader`, and
  the host copy of `ferroui-base` optimised before `build.rs` can execute, whereas `release`
  leaves build dependencies at `opt-level = 0`. Note also that single-sample cold runs over
  a multi-hour sequential sweep include thermal variation; incremental rebuilds, disk sizes,
  binary sizes, and runtime medians are the stable signal.
- **Why `fast-dev` uses `opt-level = 3` (with themes/cold crates at `"z"`) instead of
  `opt-level = 1` or `2`:** It matched `dist`'s per-crate optimisation levels, produced the
  fastest incremental rebuild (**3.06 s**) and fastest theme init (**2.36 ms**), and kept
  `target/` and binary size virtually identical to `opt-level = 2`.

## 4. How to enable it

### Submodule application (`scripts/apps/sync-workspace.py`)

Run `python3 FerroUI/scripts/apps/sync-workspace.py` to pull `[profile.fast-dev]` into your
workspace `Cargo.toml`, then run:

```sh
cargo run --profile fast-dev
cargo test --profile fast-dev
```

Artifacts live in `target/fast-dev/`, so switching between `dev`, `fast-dev`,
`fast-release` and `dist` never invalidates each other's caches.

To apply the same hybrid settings to the **default `dev` profile** (so plain `cargo run`,
`cargo test`, and IDE Run/Debug actions use it without `--profile fast-dev`), pass
`.cargo/fast-dev.toml` or include it from your application's `.cargo/config.toml`:

```sh
# One command
cargo --config FerroUI/.cargo/fast-dev.toml run
```

```toml
# MyApp/.cargo/config.toml
include = ["../FerroUI/.cargo/config.toml", "../FerroUI/.cargo/fast-dev.toml"]
```

### Application consuming FerroUI from crates.io or git

Add `[profile.fast-dev]` to your application's root `Cargo.toml`:

```toml
[profile.fast-dev]
inherits = "dev"

[profile.fast-dev.package."*"]
opt-level = 3
debug = false
overflow-checks = false
incremental = false

# Repeat for each FerroUI theme or cold crate your application uses.
[profile.fast-dev.package.ferroui-themes-winui]
opt-level = "z"

[profile.fast-dev.package.ferroui-themes-fluent]
opt-level = "z"
```

If you prefer plain `cargo run` and `cargo test` (including IDE Run/Debug buttons) to use
hybrid mode by default, replace `fast-dev` with `dev` in the `package` sections above (no
`inherits = "dev"` line needed):

```toml
[profile.dev.package."*"]
opt-level = 3
debug = false
overflow-checks = false
incremental = false

[profile.dev.package.ferroui-themes-winui]
opt-level = "z"
```

If cold build time matters more than runtime speed (for example in ephemeral CI jobs), omit
`opt-level` and only strip debug info and incremental caches from dependencies (`-21.7%`
cold build time and `-84.7%` `target/` disk usage):

```toml
[profile.dev.package."*"]
debug = false
incremental = false
```

If your application does **not** use `ferroui-hot-reload`, `ferroui-hot-patch`,
`ferroui-designer`, `ferroui-view` inspector hooks, or trimmed-theme diagnostics, you can
optionally add `debug-assertions = false` under `[profile.fast-dev.package."*"]` for an
extra ~15–18% reduction in binary size (`38.1 MB → 31.3 MB`).

## 5. Stepping into a specific dependency in a debugger

Cargo merges specific `[profile.<name>.package.<crate>]` overrides on top of `package."*"`
with higher precedence. Because omitted keys are still inherited from `package."*"`, set
**both** `opt-level = 0` and `debug = true` when debugging a dependency crate:

- **In `Cargo.toml`** (for a submodule app, place it *after* `# <<< FerroUI profiles` so
  `sync-workspace.py` preserves it):

  ```toml
  [profile.fast-dev.package.ferroui-controls]
  opt-level = 0
  debug = true
  ```

- **Per command via `--config`** (also works without duplicate-table errors for crates
  already named in `Cargo.toml`, such as `ferroui-themes-winui`):

  ```sh
  cargo \
    --config 'profile.fast-dev.package.ferroui-controls.opt-level=0' \
    --config 'profile.fast-dev.package.ferroui-controls.debug=true' \
    run --profile fast-dev
  ```

Only the overridden crate and its downstream dependents recompile; the rest of the
dependency graph remains cached and optimised.

## 6. Combining `fast-dev` with `sccache`

In stock `dev`, Cargo enables `-C incremental=...` for **path dependencies** (such as a
`FerroUI/` submodule). Because `sccache` cannot cache incremental compilations
([Compiler cache (sccache)](compiler-cache.md)), setting `RUSTC_WRAPPER=sccache` alone gets
**0% cache hits** on submodule FerroUI crates unless `CARGO_INCREMENTAL=0` disables
incremental compilation globally (which hurts your app crate's edit loop).

Because `fast-dev` sets `incremental = false` inside `package."*"` only, **every
dependency crate (including submodule path dependencies) is cacheable by `sccache`**, while
your application's workspace crates **keep `incremental = true`**. Verified empirically
with `sccache`: rebuilding a path-dependency consumer after `cargo clean` gave 0 cache hits
under stock `dev` and 100% cache replay on the path dependency under `fast-dev`.

```sh
RUSTC_WRAPPER=sccache cargo run --profile fast-dev
```

## 7. Notes for `ferroui.com/docs/next/performance/build-profiles/`

The published Starlight documentation site (`ferroui.com/docs/next/performance/build-profiles/`
and `performance/build-speed/`) is maintained outside this repository and synced from
framework commits. When updating those pages:

1. Add `fast-dev` between `dev` and `fast-release` in the profile table of
   `performance/build-profiles/`:
   - `fast-dev` | `cargo run --profile fast-dev` | Everyday app editing & debugging with
     optimised dependencies | Dependencies at `opt-level = 3` (themes `"z"`), `debug = false`,
     `overflow-checks = false`, `incremental = false`; application stays full `dev` with
     `debug-assertions` kept on for hot reload and diagnostics.
2. Add the `[profile.fast-dev]` snippet (or `[profile.dev.package."*"]` option) and the
   debugger override snippet (`opt-level = 0` + `debug = true`) to "Add the profiles to
   your application".
3. Cross-link this document (`docs/build-profiles-hybrid-dev.md`) from both
   `performance/build-profiles/` and `performance/build-speed/` (updating section 1 of
   `build-speed/`, which currently shows only `opt-level = 1` without `debug = false` or
   `incremental = false`).
