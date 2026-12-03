# Contributing to FerroUI

The rules of the code are in [docs/porting/PORTING-GUIDE.md](docs/porting/PORTING-GUIDE.md); how
pull requests are stacked and landed is in
[docs/stacked-pull-requests.md](docs/stacked-pull-requests.md); CI is described in
[docs/ci.md](docs/ci.md). This file adds the rules for binary size, which CI checks in part.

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
