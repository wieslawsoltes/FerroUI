# Known warnings: tests, samples and benchmarks

Part of the warning-free builds epic (#2052, ticket #2049). The warnings below are left in the
code on purpose: they are in the benchmark crates, where a change to the measured code or to
the timing of the harness needs the local performance gate (`scripts/perf/gate.py`) to prove it
neutral. The code stays as it is, with no `allow` attribute; the CI gate of #2051 reads this file
as the list of known exceptions.

Lines are those of `main` at the time of writing (Linux workspace build, `--all-targets`).

## tests/FerroUI.Benchmarks

The crate of the property, binding, styling, layout and declarative benchmarks of the gate.

| Place | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `base/ferro_object_binding.rs:9` | `unused_imports` (`IDisposable`) | A file of the property subsystem benchmarks. | Remove the import, then a gate run of `property_subsystem`. |
| `base/ferro_object_get_observable.rs:7` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `base/properties.rs:6` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `base/routed_events.rs:13` | `unused_imports` (`StaticType`) | Routed event benchmarks (input routing). | Remove the import, then a gate run of the routed event rows. |
| `data/binding_setup.rs:11` | `unused_imports` (`IDisposable`) | Binding benchmarks. | Remove the import, then a gate run of the binding rows. |
| `data/binding_values.rs:11` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `data/template_binding_setup.rs:6` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `data/template_binding_values.rs:6` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `data/typed_binding_setup.rs:28` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `data/typed_binding_values.rs:22` | `unused_imports` (`IDisposable`) | As above. | As above. |
| `declarative/leaving.rs:56` | `dropping_copy_types` (`drop(shared.get())`) | The measured effects read the signal; the read is what the benchmark times. | Write the read as a statement (`shared.get();`), then a gate run of the declarative rows. |
| `declarative/leaving.rs:74` | `dropping_copy_types` | As above, in the conditional effects. | As above. |
| `declarative/leaving.rs:77` | `dropping_copy_types` | As above. | As above. |
| `property_subsystem/control_write.rs:29` | `unused_imports` (`IDisposable`) | Property subsystem benchmarks. | Remove the import, then a gate run of `property_subsystem`. |
| `property_subsystem/untyped_routes.rs:143` | `unused_mut` (`let mut this`) | The set-up of the styled rows of `property_subsystem`. | Drop the `mut`, then a gate run of `property_subsystem`. |
| `text/text_block_changing_text_benchmark.rs:128` | `unused_imports` (`super::*` in the test module) | The text benchmark file. | Remove the glob import of the test module, then a gate run of the text rows. |

## tests/FerroUI.Rendering.Benchmarks

The rendering benchmark program. Most of its harness is built for macOS only; on Linux the
helpers below are compiled but not reached.

| Place | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `main.rs:5` | `unused_imports` (`FerroLocator`) | The harness of the rendering benchmarks. | Put the import, and the items below, under the `cfg` of the macOS harness, then a rendering benchmark run on macOS. |
| `main.rs:7` | `unused_imports` (`distribution`) | As above. | As above. |
| `main.rs:8` | `unused_imports` (`Value`, `json`) | As above. | As above. |
| `main.rs:9` | `unused_imports` (`black_box`, `PathBuf`, `Instant`) | As above. | As above. |
| `main.rs:11` | `dead_code` (`arg`) | As above. | As above. |
| `main.rs:240` | `dead_code` (`TextCase`) | As above. | As above. |
| `main.rs:246` | `dead_code` (`Fonts`) | As above. | As above. |
| `main.rs:248` | `dead_code` (`Fonts::new`) | As above. | As above. |
| `main.rs:291` | `dead_code` (`Scene`) | The scene the benchmarks draw. | As above. |
| `main.rs:298` | `dead_code` (`Scene::new`, `operations`, `draw`) | As above. | As above. |
| `main.rs:468` | `dead_code` (`frame`) | The timed frame of the harness. | As above. |

## samples/GauntletBenchmark

The gauntlet benchmark of the gate and the chat benchmark.

| Place | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `chat.rs:27` | `unused_imports` (`ILockedFramebuffer`) | The chat benchmark. | Remove the import, then a run of the chat benchmark. |
| `gauntlet.rs:27` | `unused_imports` (`ILockedFramebuffer`) | The gauntlet benchmark of the gate. | Remove the import, then a gate run of `gauntlet`. |
| `gauntlet.rs:35` | `unused_imports` (`IInsetsManager`) | As above. | As above. |
| `perf_data.rs:77` | `dead_code` (field `id` is never read) | A field of the data the benchmark builds and shows; removing it changes the layout of the rows. | Remove the field after a gate run of `gauntlet`. |
| `tests/frame_gate.rs:374` | `unused_variables` (`renderer`) | The frame gate test of the benchmark (harness timing). | Drop or use the binding, then a run of the frame gate. |
| `app.rs:16` | `unused_imports` (`PathBuf`) | The harness of the benchmark, in the browser build (`wasm32-unknown-emscripten`), where the files it reads and writes are not built. | Put the import under the `cfg` of the targets that write files, then a gate run of `gauntlet`. |
| `measurement.rs:10` | `unused_imports` (`ElementComposition`) | The measurement of the frames, in the browser build. | Put the imports under the `cfg` of the native measurement, then a gate run of `gauntlet`. |
| `measurement.rs:11` | `unused_imports` (`DispatcherPriority`, `Dispatcher`) | As above. | As above. |

## samples/GauntletBenchmark.iOS

The gauntlet benchmark on iOS.

| Place | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `main.rs:65` | `unused_variables` (`requested`) | The choice of the renderer at the start of the benchmark; only a build with a ProGPU backend reads it. | Put the binding under the `cfg` of the ProGPU features, then a run of the benchmark on iOS. |

## samples/GauntletBenchmark.Android

The gauntlet benchmark on Android.

| Place | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `application.rs:110` | `unused_variables` (`requested_renderer`) | The choice of the renderer at the start of the benchmark; only a build with a ProGPU backend reads it. | Put the binding under the `cfg` of the ProGPU features, then a run of the benchmark on Android. |
