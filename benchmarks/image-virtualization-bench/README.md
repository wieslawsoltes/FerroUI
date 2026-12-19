# FerroUI vs GPUI — Virtualized Image Memory, Latency & Quality Benchmark Suite

Process-isolated, cross-platform benchmark application comparing image memory handling, frame latency distributions (`p50`/`p95`/`p99`/`max`/drift), and visual quality (`PSNR`, `SSIM`, atlas bilinear halo bleed, live `WriteableBitmap` refresh) across all FerroUI render backends and GPUI reference targets.

## Backends Covered

| Slug | Engine | Architecture |
|---|---|---|
| `progpu` | FerroUI ProGPU (C++ Native) | VT-S3-FIFO (`32/16/12 MiB`) + 2D ShelfAtlas (`576²`/`1088²`, 1px halo) + Cold Encoded/QOI CPU backing |
| `progpu-rust` | FerroUI ProGPU.Rust (`wgpu 31`) | VT-S3-FIFO (`32/16/12 MiB`) + 2D ShelfAtlas (`576²`/`1088²`, 1px halo) + Cold Encoded/QOI CPU backing |
| `skia-graphite` | FerroUI Skia Graphite (Metal / Vulkan) | VT-S3-FIFO (`32/16/12 MiB`) + Weak-token GPU-hit fast path + Cold Encoded/QOI CPU backing + 4× smaller BandRecorder |
| `skia-ganesh` | FerroUI Skia Ganesh (Vulkan) | VT-S3-FIFO (`32/16/12 MiB`) + Immediate retired purge + Cold Encoded/QOI CPU backing |
| `skia-raster` | FerroUI Skia Raster (CPU) | Cold Encoded/QOI CPU backing + clip-culling |
| `vello-hybrid` | FerroUI Vello Hybrid (`wgpu`) | VT-S3-FIFO (`32/16/12 MiB`) + 2D ShelfAtlas (`#2323` halo) + Zero-copy uploads + Cold CPU backing |
| `vello-gpu` | FerroUI Vello GPU (Compute) | Tighter VT-S3-FIFO (`16/8/6 MiB`) + 2D ShelfAtlas + 128-entry `ImagePlace` cap + Cold CPU backing |
| `vello-cpu` | FerroUI Vello CPU | Bounded `16/8/6 MiB` scan-resistant image cache + `12/6 MiB` zero-copy mipmap cache |
| `gpui-lru-64m` | GPUI Tuned Reference (`wgpu`) | Best-case manually-tuned 64 MiB LRU + `1024×1024` (`4 MiB`) Polychrome atlas pages + uncompressed CPU `RenderImage` |
| `gpui-retain-all` | GPUI Default Reference (`wgpu`) | Default `RetainAllImageCache` + `1024×1024` (`4 MiB`) Polychrome atlas pages + uncompressed CPU `RenderImage` |

## Six Virtualized Image Scenarios

1. **`photo_stream_virtualized`** — Virtualized photo stream (48–96 photographic PNGs kept in view-model, 12 visible in 4×3 grid, forward scroll + back-scroll oscillation + idle + close).
2. **`dense_thumbnail_gallery`** — 150–180 simultaneous mixed `128²`/`256²` visible thumbnails (stresses 2D ShelfAtlas packing beyond legacy 128-slot limits).
3. **`highres_decode_to_width`** — 24–48 high-resolution `1280×960` JPEG/PNG photos decoded directly to `320px` thumbnails via `load_bitmap_to_width(..., HighQuality)` with PSNR/SSIM comparison against a Mitchell-Netravali reference.
4. **`rapid_burst_idle_reclaim`** — Rapid trackpad/touch fling across 40–80 `1024×1024` images (up to 320 MiB raw pixels) followed by sudden idle stop + debounced reclaim.
5. **`page_lifecycle_cycles`** — 4–5 full Open/Scroll/Close gallery page navigation cycles verifying flat baseline return (zero memory leak).
6. **`quality_and_edge_bleed_probe`** — Fractional-scale ShelfAtlas bilinear edge-bleed probe + live `WriteableBitmap` mutation verification.

## Usage

Build & run (uses only cached FerroUI workspace crates by default; zero extra root `Cargo.lock` entries). The manifest is a workspace of its own whose `release` profile has the settings of the framework's
`dist`, the build that ships (fat LTO, one code generation unit, no symbols):

```bash
cargo run --release --manifest-path benchmarks/image-virtualization-bench/Cargo.toml -- \
  --scale quick \
  --markdown benchmarks/image-virtualization-bench/RESULTS.md \
  --json target/image-bench.json \
  --html target/image-bench.html
```

Include Skia Graphite on Vulkan (Linux/Windows):

```bash
cargo run --release --manifest-path benchmarks/image-virtualization-bench/Cargo.toml \
  --features skia-graphite-vulkan -- --scale full
```
