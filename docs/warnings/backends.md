# Known warnings: platform backends and renderers

Part of the warning-free builds epic (#2052), ticket #2047. These warnings are left in the code on
purpose: a fix could change the code on a rendering, frame or GPU path, the layout of a type those
paths use, or the instantiation of generic code, so it needs a run of the local performance gate
first. The code is unchanged and carries no `allow` for them.

| File:line | Lint | Builds | Why a fix could affect performance | What a fix needs |
|---|---|---|---|---|
| `src/Skia/FerroUI.Skia/gpu/i_skia_gr_context.rs:138` | `deprecated` (`AtomicU64::fetch_update`, renamed `try_update`) | every build of `ferroui-skia` with a current toolchain | `next_frame_context_id` runs for every frame context of the Ganesh and Graphite contexts; `try_update` also needs a newer Rust than the workspace baseline (1.89) | move to `try_update` when the baseline allows it, or to a `compare_exchange` loop, with a gauntlet and wall gate run |
| `src/Skia/FerroUI.Skia/leased_gpu_bitmap.rs:34` | `dead_code` (field `owner` is never read) | Linux with the Vulkan route of Skia | `LeasedGpuBitmap` is the bitmap of every leased GPU frame; the field only keeps the storage of a DMA-BUF frame alive, so it is written and dropped but never read | rename the field to `_owner` (or widen the existing `cfg_attr` to every target), after a gate run of the media frame benchmarks |
| `src/Skia/FerroUI.Skia/geometry_impl.rs:88` | `dead_code` (method `Shared::set` is never used) | every build of `ferroui-skia` | generic method of the value cell the geometries share between the UI and render threads | remove the method, after a gate run of the geometry and gauntlet benchmarks |
| `src/Vello/FerroUI.Vello/drawing_context_impl.rs:216` | `dead_code` (variant `SavedKind::PixelSource` is never constructed) | `ferroui-vello` without `gpu`, `hybrid` or `hybrid-webgl` | an enum of the state stack of every drawing context; putting the variant under a `cfg` changes the type and the `match` in `restore` | put the variant and its arm under `any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")`, after a gauntlet and wall gate run on Vello |
| `src/Vello/FerroUI.Vello/geometry_impl.rs:157` | `dead_code` (struct `Shared` and its `new`, `get`, `set` are never used) | every build of `ferroui-vello` | generic type of the geometry module | remove the type, after a gate run of the geometry benchmarks on Vello |
| `src/Vello/FerroUI.Vello/scene/vello_cpu_scene_sink.rs:52` | `dead_code` (function `with_prepared` is never used) | `ferroui-vello` without `gpu` or `hybrid` | generic function on the path flattening of every draw of the GPU and hybrid sinks, with its thread-local scratch path | put the function and `SCRATCH_FLATTEN` under `any(feature = "hybrid", feature = "gpu")`, after a gauntlet and wall gate run on Vello |
