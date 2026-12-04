# Contributing to FerroUI

The rules of the code are in [docs/porting/PORTING-GUIDE.md](docs/porting/PORTING-GUIDE.md); how
pull requests are stacked and landed is in
[docs/stacked-pull-requests.md](docs/stacked-pull-requests.md); CI is described in
[docs/ci.md](docs/ci.md). This file adds the rules for binary size, which CI checks in part.

## Validate locally, then use CI once

The CI runners are limited, so a pull request uses them once, when its code is final:

1. Build and test the change locally (the commands of the jobs are in the workflows and in
   [docs/ci.md](docs/ci.md)); `scripts/ci/changed_areas.py` says which jobs CI would run for it.
2. Open the pull request as a draft (`gh pr create --draft`), or split the work into a stack of
   drafts. A draft runs no workflow.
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
6. Give a generic function that is instantiated per call site a non-generic core.
7. Share per-type descriptors instead of instantiating them per type; keep no single function
   above about 50 kB in the size report.
8. State the reason next to each per-package `opt-level` of the browser and `dist` profiles.
9. Record the size before and after in every pull request that changes it
   (`scripts/browser/module-sizes.mjs`, `scripts/browser/wasm-size-report.py --map`, the input
   `samples` of the Performance workflow); start-up, gated on the first frame, does not get
   slower.

`python3 scripts/conventions/size-rules.py --check --duplicates` checks rules 1 and 5 (the
conventions job of CI runs it). A new case is fixed, or recorded with its reason in
`scripts/conventions/size-rules-allowlist.txt`.
