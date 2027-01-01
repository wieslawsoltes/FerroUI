# Contributing to FerroUI

The rules of the code are in [docs/porting/PORTING-GUIDE.md](docs/porting/PORTING-GUIDE.md); how
pull requests are stacked and landed is in
[docs/stacked-pull-requests.md](docs/stacked-pull-requests.md); CI is described in
[docs/ci.md](docs/ci.md). This file adds the rules for compiler warnings and binary size, which CI checks.

## No compiler warnings (mandatory)

Every crate of this repository builds without compiler warnings: the framework crates, the
components, tools, tests, samples and benchmarks, on every target and feature set CI builds. An
application that builds against FerroUI then sees warnings from its own code only. A pull request
that adds a warning does not land; CI builds every crate with warnings as errors (#2051).

- Fix the cause. Remove dead code; put code that only some targets or features use under the
  `cfg` of its callers; use the current name of a deprecated item.
- No `#![allow(...)]` at crate or module level to hide a warning. An `#[allow(...)]` on a single
  item is acceptable only with a comment that says why the warning cannot be avoided (for example
  in generated code, whose use the generator cannot know).
- Generated code (compiled XAML, view builders, type tables) compiles without warnings in the
  crate that includes it; fix the generator, not its output.
- Check the targets and features a change touches before pushing: `cargo check` of the changed
  crates for each target CI builds them for, with and without their optional features. A warning
  that only one target or feature shows is still a warning. The gate of CI reads the JSON messages
  of cargo the same way by hand: `cargo check --all-targets -p <crate> --message-format=json |
  python3 scripts/conventions/warnings_gate.py check --cargo-json -` (docs/ci.md, section 5).
- Performance-sensitive code is the exception: a warning whose fix could change performance stays
  as it is until a run of the local performance gate shows the fix neutral. This covers code on the
  hot paths of the property system, layout, styling, rendering, text, input and collections, the
  layout of types those paths use, and code whose inlining could change. Such a warning is listed
  in `docs/warnings/` (file and line, lint, why it is performance-sensitive, what a fix needs); the
  CI gate treats the listed ones as known. The format of a row the gate reads is in docs/ci.md,
  section 5; remove the row when its warning is gone.
- Clippy runs separately with `-D warnings` (docs/ci.md).

## Validate locally, then use CI once

The CI runners are limited, so a pull request uses them once, when its code is final:

1. Build and test the change locally (the commands of the jobs are in the workflows and in
   [docs/ci.md](docs/ci.md)); `scripts/ci/changed_areas.py` says which jobs CI would run for it.
   What a macOS, Linux, Windows or WSL machine needs for that, including the GPU in WSL, and the
   checks to run before pushing, are in
   [docs/development-environment.md](docs/development-environment.md).
2. Open the pull request as a draft (`gh pr create --draft`), or split the work into a stack of
   drafts. A draft runs no workflow. A stack is one line, never a tree: the parts of one area
   (a core and its platform parts, say) follow each other, each based on the one before it, so
   the area has one top and runs CI once. Two parts based on the same branch would each be a
   top and each run the full checks.
3. Mark only the top part of the stack ready (`gh pr ready <number>`). It runs the checks of every
   file of the whole stack; the parts below it run nothing heavy.
4. Land the stack when the top is green: `scripts/stack/stack.py land <number>` (it marks the parts
   below ready and merges them all at once).

Keep a stack up to date by merging `main` into its bottom part and each part into the one above it,
never `main` into an upper part alone. A full run of one workflow on a draft is
`gh workflow run <file> --ref <branch>`.

## Binary size and browser modules

Every application pays for what a library links, and a browser visitor downloads and compiles it.
The rules, with their reasons and the measured cases, are in
[docs/binary-size.md, section 10](docs/binary-size.md#10-hard-rules-for-binary-size-and-browser-modules):

1. Do not embed a file of 256 kB or more in a library unless it is behind a Cargo feature, with a
   way to be a file of the browser site (docs/apps.md, section 5).
2. Give each theme of a library a typed constructor that builds that theme alone; do not load a
   library's theme by URI after its `register_types()`, which links every theme of the crate.
3. A library must not need a global framework feature (`ferroui-base/type-tables`,
   `full-themes`) for its bindings to work; register the metadata its bindings read, bounded to
   the library.
4. Put heavy optional capabilities behind features, and never enable a system or native feature
   (system fonts, fontconfig, file mapping) on `wasm32`.
5. Do not add a second version of a crate to the browser or desktop graph without recording why.
6. Give a generic function that is instantiated per call site a non-generic core, and outline cold
   first-use registration (`#[cold] #[inline(never)] #[optimize(size)]`, with `core::hint::cold_path()`
   on cold branches) so hot accessors do not duplicate setup code. Apply `#[optimize(size)]` to
   out-of-line (`#[inline(never)]`), function-pointer/table targets, cold `async fn` state machines,
   compiled XAML builders, and medium-to-large cold bodies — not to tiny 1–3 line inlineable wrappers
   or thin dispatchers whose body is mostly `LocalKey::with` property-accessor calls (LLVM's `minsize`
   suppresses inlining `LocalKey::with` and adds `.eh_frame` overhead; docs/binary-size.md, section 4.45).
   Inside crates compiled at `opt-level = "s"` or `"z"` in `dist` (such as `ferroui-controls` and
   `ferroui-controls-color-picker`), mark hot per-frame layout, render, text-layout, lifecycle, and
   pixel inner loops `#[optimize(speed)]` and verify with alternating A/B `ferroui-frame-benchmarks`
   runs (docs/binary-size.md, section 4.46).
7. Share per-type descriptors and per-owner accessors instead of instantiating vtables per type
   (use typed `unsafe fn(&FerroObject)` function pointers or `#[repr(transparent)]` shared storage
   with trusted property-store reads such as `StoredRef`/`StoredWeakRef`); keep no single function
   above about 50 kB in the size report.
8. State the reason next to each per-package `opt-level` of the `browser`, `dist`, and `dist-pgo` profiles.
9. Record the size before and after in every pull request that changes it
   (`scripts/browser/module-sizes.mjs`, `scripts/browser/wasm-size-report.py --map`, the input
   `samples` of the Performance workflow); start-up, gated on the first frame, does not get
   slower.
10. Do not add a rarely called member to a start-up platform vtable; expose it through an extension
    trait and lazy state (docs/binary-size.md, section 10, rule 10).
11. Use compiler and toolchain features for OOP trimming and profile-guided layout before adding
    invasive manual boilerplate: constant-fold type checks with `TypeId::of::<T>()`, keep
    `trim-paths = "object"` in release/dist profiles, keep optional dialog/subsystem/converter
    metadata lazy, support `--cfg ferroui_no_reflection` for compiled-only builds, and validate
    shipping builds with `-C link-arg=-fuse-ld=lld -C link-arg=-Wl,-z,pack-relative-relocs`
    (Linux `DT_RELR`, glibc >= 2.36) + `-C link-arg=-Wl,--icf=safe` + `ONE_BODY`
    (`-C llvm-args=-enable-global-merge-func`), `-C llvm-args=-enable-machine-outliner=always`
    (ARM64 and Linux x86_64 LLVM 23+), `tools/ferroui-llvm-pass` (`scripts/ferroui-llvm-trim.py`,
    optionally with `--pgo-profile`), LLVM IRPGO (`--profile dist-pgo`, `scripts/perf/pgo_build.py`),
    and startup symbol ordering (`scripts/perf/gen_order_file.py`).

`python3 scripts/conventions/size-rules.py --check --duplicates` checks rules 1 and 5 (the
conventions job of CI runs it). A new case is fixed, or recorded with its reason in
`scripts/conventions/size-rules-allowlist.txt`.

`python3 scripts/ci/check_feature_coherence.py --check-wasm` verifies Cargo feature coherence across
multi-target graphs (preventing silent feature-unification splits across shared `ferroui-base`
dependencies and keeping `wasm32-unknown-emscripten` free of native-only leaf features); CI runs it
in the conventions job.

## C ABI: pay only for what you use

The comprehensive C ABI and language binding guidelines — covering full API surface coverage
(`ferroui.h` + model format 2), 4-layer pay-for-use binary size optimization, zero-copy
shared-memory performance optimization, and verification gates — are in
[docs/c-abi-guidelines.md](docs/c-abi-guidelines.md).

A C application links the part of the ABI it uses, and nothing else may grow its library. The
gate is docs/c-abi.md, section 17.2; the design is #2118.

1. Put a new area of the C ABI in a crate of its own (`ferroui-capi-<area>`), an optional
   dependency of `ferroui-capi` behind the feature of the area, listed in the `areas` of the API
   model with its pay-for-use budget. The core crate keeps its dependencies.
2. Add no global roots: no `#[used]`, no link-section registries, no constructors and no static
   tables that name generated functions. A table of functions is generated per selection.
3. Write thin shims: a small, non-generic function per call that calls a non-generic core, with
   the panic boundary, the check of the thread and the error reporting in shared helpers.
4. Resolve symbols lazily in the bindings, so a library built for a selection loads and an absent
   call reports `FERRO_NOT_SUPPORTED`.
5. Put the rows of the size gate in the pull request: the Performance workflow with `capi` and a
   `baseline` (`capi_growth` names the manifests that use the change). The per-application
   libraries and the static programs of the manifests that do not use the change stay at +0.
6. Give a reason in the pull request for a new dependency of the core
   (`scripts/capi/allowed-dependencies.json`, checked by `python3 scripts/capi/size_gate.py
   deps`).
7. **C ABI coverage gate (#2103):** every new public API item comes with its C path (regenerate
   the ABI, model and bindings with `python3 scripts/generate_api_model.py` and the binding
   generators) or an explicit exclusion with a concrete reason in `bindings/model/exclusions.json`
   (checked by `python3 scripts/capi/coverage_gate.py --check-stale`, docs/c-abi.md, section 20.4).
   Stale exclusions that no longer match any uncovered item must be removed.

## FerroUI.DotNet: the C ABI only

Changes under `bindings/dotnet` follow the mandatory rules of
[docs/dotnet-architecture.md, section 2.1](docs/dotnet-architecture.md#21-mandatory-rules-for-every-change):
no hacks in C# to pass tests, nothing that bypasses the C ABI, memory is shared and not copied, and
performance is part of the work. What the ABI lacks is added to its generator.

C# written by hand only becomes less: `python3 scripts/dotnet_handwritten.py --check` fails in a pull request that adds lines,
functions of the library declared by hand, or places with `unsafe` outside of generated code. Record less with `--write`.

[docs/dotnet-boundary-map.md](docs/dotnet-boundary-map.md) shows every place where .NET and FerroUI meet. It is written
from the model in `formal/FerroLean/Bindings/DotNet`: a change of a boundary changes the model, the code and the page in one
commit (`cd formal && lake exe export_conformance --dotnet ..`), and `python3 formal/tools/verify.py` checks all three.

## Performance benchmark gates: frame-time-over-time rule

Average FPS and mean frame time hide periodic frame drops, cache/atlas eviction storms, and
progressive slowdowns over time (especially on the `patchwork` benchmark). Every
rendering, compositor, layout, text, or backend performance gate and PR report **must** evaluate
and include **frame-time-over-time graphs** rather than relying on averages alone:

1. **Always include `patchwork/17` alongside `gauntlet/16` and `wall/20`** when gating rendering
   or frame-loop changes (`cargo test -p gauntlet-benchmark --release --test frame_gate -- --ignored --nocapture --test-threads=1`
   or `python3 scripts/perf/gate.py --only gauntlet --surface metal`).
2. **Gate on tail latency, burst windows, and over-time stability — never mean/average FPS alone**:
   - Tail frame times: `wall_p95_ms`, `wall_p99_ms`, and `wall_max_ms`
   - Sustained jank bursts: `worst_window_ms` (worst 16-frame rolling average)
   - Progressive degradation: `drift_ratio` (late-quarter / early-quarter mean; limit `<= 1.25x`
     when `late - early > 0.50 ms`)
   - Frame-drop hitch rate: `spike_pct` (% of frames above `max(2 * p50, p50 + 4 ms)`; limit `<= 3.0 %`)
3. **Include over-time graphs in PR descriptions**: run `scripts/perf/gate.py` with `--markdown`
   (which emits the 24-bucket sequential timeline sparklines and Mermaid `xychart-beta` charts)
   and optionally `--graph <path.svg>` for standalone visual inspection. Use
   `GATE_SAMPLES_JSON=<path>` when diagnosing exact frame indices of hitches or drift.

## Styles and the style engine

How the style engine works, what each of its optimizations measured and where its time goes is in
[docs/style-engine.md](docs/style-engine.md); how to write styles, themes and controls it runs fastest,
how to measure it, and the steps every change of the engine takes (both engines side by side, the
specification vectors, a Lean law, a deviation row, the benchmark, the documentation) are in
[docs/style-performance.md](docs/style-performance.md).

Where the whole path from .NET to the screen loses time, and the order in which it is changed, is in
[docs/performance-review.md](docs/performance-review.md).

## Theme-switching performance rules

Switching `ActualThemeVariant` (Light ↔ Dark ↔ HighContrast) must behave like a single-pass
color/brush update + repaint — never a full-tree re-layout, re-shaping storm, or O(N²)
notification cascade (see `docs/porting/desktop-performance.md`, section 9.112, and #2396):

1. **Zero layout invalidation on color-only brush changes**:
   - Plain `TextBlock::Foreground`, `TextPresenter::Foreground`/`SelectionForegroundBrush`,
     `Shape::Stroke` (`Some -> Some`), and `Border` brushes must **not** call
     `invalidate_measure()` or drop shaped HarfBuzz runs/`TextLayout`. Paint plain `TextBlock`
     foreground swaps via `TextLayout::draw_with_foreground` (rebuilding lazily only if
     `text_layout()` is inspected externally), and only invalidate measure on `Shape::Stroke`
     when brush presence changes (`old.is_some() != new.is_some()`).
2. **O(1) theme-switch `DynamicResource` resolution and theme-invariant skipping**:
   - Implement non-materializing `may_vary_by_theme` and `contains_resource_key` on every custom
     `IResourceNode` / `ResourceProviderImpl` (never materialize `Deferred`/`IndexedDeferred`
     entries in inactive theme variants).
   - Keep theme-invariant `DynamicResourceExpression`s unsubscribed from
     `actual_theme_variant_changed` (while retaining `resources_changed` so dynamic dictionary
     edits re-subscribe and refresh) and preserve `ApplicationHost`'s pre-cast
     `(key, theme, target_type)` string resource cache and `ColorToBrushConverter` ARGB brush
     interning.
   - Only clear a `DynamicResourceExpression`'s resolution cache on `resources_changed` when
     `e.is_newer_than(looked_up_at)` is true.
3. **Use per-property `property_changed_for` instead of wildcard `property_changed`**:
   - Binding expressions and expression nodes (`TemplateBindingExpression`, `DataContextNode`,
     `TemplatedParentNode`, `FerroPropertyAccessorNode`, and new binding accessors) must subscribe
     via `FerroObject::property_changed_for(property_id, ...)` so `hears_inherited` pruning stays
     intact and theme switches do not fan out across unrelated property listeners.
4. **No O(K²) handler removal, leaked value frames, or redundant OS broadcasts**:
   - Shared theme brushes and global events can accumulate hundreds to thousands of FIFO
     subscribers; keep `HandlerList` sparse tombstoned compaction above 32 entries.
   - Always retain and replace (set new before disposing old) the `Subscription`/`IDisposable`
     returned by `set_value_with_priority` (e.g. `TopLevel::application_theme_value`) so repeated
     theme toggles never leak `ImmediateValueFrame`s.
   - In `IPlatformSettings::color_values_changed` listeners (`SystemAccentColors`, `SystemColors`),
     skip `notify_hosted_resources_changed` when the observed colors are unchanged.
5. **Gate theme-switching and resource/property PRs**:
   - Run `frames/theme_switch` (`scripts/perf/gate.py --only frames --frames-filter theme_switch`
     on raster and Metal), `FERROUI_BENCH_FILTER=ThemeSwitch cargo test --release -p ferroui-benchmarks --lib run_benchmarks -- --ignored --nocapture`,
     `cargo test --release -p control-catalog --lib theme_switch_benchmark -- --ignored --nocapture`
     (and `theme_switch_updates_rendered_pixels_on_catalog_pages`), and verify zero element-size
     growth with `sizes_of_an_element`.

## Documenting optimizations across repositories

Whenever a binary-size, startup, rendering, or compiler/toolchain optimization is implemented,
contributors **must** document it and propagate the recommended flags/defaults across all three
repositories:

1. **`wieslawsoltes/FerroUI` (this repository)**:
   - Record before/after measurements, IR/symbol findings, and commands in `docs/binary-size.md`
     (or the relevant performance guide under `docs/porting/`).
   - Update `CONTRIBUTING.md`, `docs/apps.md`, and `docs/porting/PORTING-GUIDE.md` whenever new
     rules, Cargo profiles, `--cfg` flags, or toolchain plugins are introduced.
2. **`FerroUI/docs`**:
   - Update `docs/content/next/performance/size.md`, `docs/content/next/performance/build-profiles.md`,
     and `docs/content/next/performance/measure.md` (and the active release directory when the
     technique also applies to the published release).
3. **`FerroUI/templates`**:
   - Update the application template manifests (`Cargo.toml`), build profiles/flags, template
     `README.md` files, and `CONTRIBUTING.md` so newly scaffolded projects adopt the optimization
     automatically.
