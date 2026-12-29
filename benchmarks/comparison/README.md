# The framework comparison's FerroUI application, from this checkout and from the published crates

The public framework comparison measures a FerroUI application of its own: the gauntlet, the
still wall and the patchwork with its chat, written on FerroUI's declarative layer
(`ferroui-view`). It is not `samples/GauntletBenchmark`, which is the same screens written with
the controls themselves. What the comparison publishes for FerroUI is what that application
does, so this directory builds it against the FerroUI of this checkout and measures it with the
comparison's own harness, beside the same application built from the published crates.

| Path | What it is |
| --- | --- |
| `upstream/` | The comparison's repository, a git submodule. Nothing in it is changed. |
| `ferroui-local/Cargo.toml` | A manifest of this repository for the comparison's application (`upstream/.../ferro-app/src/main.rs` and its data crate `perf-data`), with the FerroUI crates of this checkout as path dependencies. |
| `compare.py` | Builds the two sides and runs the comparison's harness on each. |

The two sides:

- **local**: `ferroui-local/Cargo.toml`. FerroUI is this checkout.
- **official**: the comparison's own `ferro-app/Cargo.toml`. FerroUI is the published version
  that manifest names.

Both use the published Skia binding and the comparison's release profile, so they differ in
FerroUI alone.

## Using it

The submodule is not fetched by a clone (`update = none` in `.gitmodules`); fetch it once:

```sh
git submodule update --init --checkout benchmarks/comparison/upstream
```

Build and measure:

```sh
python3 benchmarks/comparison/compare.py build
python3 benchmarks/comparison/compare.py run --scenario gauntlet:16 --rounds 2
```

`run` prints, for a first start and a second start of each scenario, the frames a second over
the run, the time to the first frame and the CPU a frame, for the two sides beside each other.
The harness is the comparison's (`desktop.py`): it measures from outside the application, needs
macOS, a display at 60 Hz and its frame counter (`upstream/.../framecount/build.sh`),
and refuses a display on which something else moves. `--diagnostic` measures anyway, for work
in progress. Its other arguments (`--scenario NAME[:TIER]`, `--rounds N`, `--run SECONDS`) pass
through; the comparison's README describes the screens and the tiers.

To move the comparison's sources forward, check out the wanted commit in `upstream/` and commit
the submodule; when the comparison's manifest changes its dependencies, `ferroui-local/Cargo.toml`
follows it by hand.

## The launches over time

`run` gives one number for a whole launch. `scripts/perf/timeline_report.py` draws the launch
itself from the reports the harness writes, as one HTML file that needs no network: the frames of
each second, the time of every frame with a lane for each application, the CPU time per frame and
the memory.

```sh
python3 scripts/perf/timeline_report.py --out timelines.html round-1/report.json round-2/report.json
```

Each report is a round. The page shows the median launch of an application, or the launch of the
round that is picked, and a table of every second.

## Proposals for the comparison's program (#822)

`proposals/` holds three changes of the comparison's program that cost time no change of the
framework removes as cheaply, as patches of `ferro-app/src/main.rs`: the data and the state of
the gauntlet made only in its branch (`0001`), a progress bar that attaches its two columns once
(`0002`), and one series of samples for both shapes of a sparkline (`0003`). `proposals.py`
applies them to scratch copies of the program in the target folder, builds those beside the
program as it is, and runs the comparison's harness on all of them, so that what the program
gains is not counted as a gain of the framework:

```sh
python3 benchmarks/comparison/compare.py build local
python3 benchmarks/comparison/proposals/proposals.py build --sides local --variants 1,2,3,123
python3 benchmarks/comparison/proposals/proposals.py run --sides local --variants as-is,1,2,3,123 --scenario gauntlet:16 --rounds 3
```

The submodule is not changed and the copies are not committed. Whether to propose the changes to
the comparison is the owner's decision; the numbers go to #822.

## What it is not

It is not part of the workspace (the root manifest excludes this directory), not built by the
continuous integration, and not a suite of the local gate (`scripts/perf/gate.py`), whose scenes
run without a display. Findings made here are recorded in
`docs/porting/desktop-performance.md` (sections 9.81 and 9.82 are the first).

The comparison's sources are under the licences its repository states (`Apache-2.0 OR MIT` for
the application and its data crate).
