# Known warnings: components and benchmark crates

The warnings of the components (`components/FerroBoard`, `components/FerroRibbon`) and the
benchmark crates (`benchmarks/gui-bench`, `benchmarks/comparison`) that are left in the code on
purpose, because a fix could change the performance of a hot path or what a benchmark measures.
Each one stays as it is until a run of the local performance gate shows that its fix is neutral.
The code carries no `allow` attribute for them; this file is the list of known exceptions the
warnings-as-errors gate (#2051) reads.

The warnings removed in the clean-up (#2056) are not listed here.

## Components

No warning of the components is left: the CI builds of FerroRibbon (Linux, macOS, Windows) and
of FerroBoard (Linux) reported only warnings whose fix changes no compiled code of a library:
unused imports, an unused test helper, a repeated manifest field and a dependency kept for its
feature alone.

## Benchmark crates

The benchmark crates are harnesses: a change of their code can change what they measure, so a
warning in them is never fixed in passing, only listed here.

- `benchmarks/gui-bench` (`ferroui-gui-bench`) and `benchmarks/comparison/ferroui-local`
  (`perf-compare-ferro-local`, with `ferroui-view-bench`) are workspaces of their own, left out
  of the root workspace, and no CI workflow builds them. Their default builds compile Skia from
  its sources, so they are not built for this list either: no warning of them is known.
- The program of the comparison (`benchmarks/comparison/upstream`) is a submodule of another
  repository and is never changed here.

| Location | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| (none known) | | | |
