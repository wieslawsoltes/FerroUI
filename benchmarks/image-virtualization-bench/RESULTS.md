# FerroUI vs GPUI — Virtualized Image Memory & Performance Benchmark

- **Platform**: `linux-x86_64`
- **Isolation**: One fresh child process per `(backend, scenario)` so OS allocators & GPU heaps never contaminate across runs.
- **Memory metric**: Physical delta above post-warmup baseline (`PSS` on Linux `/proc/self/smaps_rollup`, `phys_footprint` + `MTLDevice.currentAllocatedSize` on macOS, `PrivateUsage` on Windows).

## Virtualized Photo Stream (48x 512² PNG, 12 visible)

_Encoded PNG view-model + forward scroll + back-scroll oscillation + idle + close_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 70.62 | 70.62 | 70.60 | 49.14 | 35.69 | 0.72x | 1.39 | 12.03 | 17.56 | 18.29 | +2.47 ms (+60.3%) |
| FerroUI ProGPU.Rust (wgpu) | 62.20 | 62.20 | 62.16 | 40.69 | 40.69 | 0.63x | 1.81 | 12.29 | 17.62 | 21.08 | +1.76 ms (+31.0%) |
| FerroUI Skia Ganesh (Vulkan) | 56.44 | 56.44 | 56.44 | 12.86 | 12.86 | 0.58x | 0.49 | 14.17 | 34.27 | 35.14 | -4.60 ms (-85.2%) |
| FerroUI Skia (Raster CPU) | 56.55 | 56.55 | 56.55 | 53.67 | 53.67 | 0.58x | 13.50 | 14.12 | 14.17 | 14.33 | -0.05 ms (-0.3%) |
| FerroUI Vello Hybrid (wgpu) | 60.51 | 60.51 | 60.51 | 39.05 | 39.05 | 0.62x | 24.01 | 30.48 | 33.57 | 72.12 | -8.03 ms (-26.5%) |
| FerroUI Vello GPU (Compute) | 71.52 | 71.52 | 71.52 | 50.64 | 50.64 | 0.73x | 32.02 | 38.50 | 39.91 | 86.28 | -4.34 ms (-11.6%) |
| FerroUI Vello CPU | 70.31 | 70.31 | 70.31 | 70.32 | 0.00 | 0.72x | 5.36 | 12.52 | 15.21 | 16.04 | +6.15 ms (+99.9%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 98.10 | 98.10 | 98.10 | 98.10 | 61.22 | ref | 0.43 | 0.57 | 6.16 | 15.43 | -2.21 ms (-93.0%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 98.10 | 98.10 | 98.10 | 98.10 | 62.23 | ref | 0.47 | 2.66 | 6.49 | 15.94 | -2.47 ms (-89.7%) |

## Dense Thumbnail Gallery (150 simultaneous 128²/256² tiles)

_Exceeds legacy 128-slot texture limits; measures ShelfAtlas packing efficiency_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 76.76 | 76.76 | 76.73 | 67.54 | 65.66 | 0.88x | 8.64 | 30.60 | 46.67 | 46.67 | -17.61 ms (-77.4%) |
| FerroUI ProGPU.Rust (wgpu) | 68.53 | 63.66 | 63.08 | 53.89 | 52.01 | 0.78x | 12.71 | 28.87 | 74.23 | 74.23 | -14.82 ms (-54.3%) |
| FerroUI Skia Ganesh (Vulkan) | 95.40 | 83.43 | 82.96 | 52.13 | 52.13 | 1.09x | 2.71 | 28.61 | 156.49 | 156.49 | +1.69 ms (+23.6%) |
| FerroUI Skia (Raster CPU) | 21.67 | 21.67 | 21.67 | 3.47 | 3.47 | 0.25x | 19.36 | 20.17 | 20.18 | 20.18 | +0.15 ms (+0.8%) |
| FerroUI Vello Hybrid (wgpu) | 84.07 | 84.07 | 84.07 | 74.89 | 78.39 | 0.96x | 28.52 | 30.56 | 109.95 | 109.95 | -16.15 ms (-36.0%) |
| FerroUI Vello GPU (Compute) | 141.47 | 141.47 | 141.47 | 133.54 | 133.54 | 1.62x | 44.17 | 53.22 | 217.36 | 217.36 | -37.53 ms (-46.9%) |
| FerroUI Vello CPU | 40.82 | 40.82 | 40.82 | 40.82 | 21.13 | 0.47x | 10.64 | 12.31 | 23.80 | 23.80 | -2.61 ms (-19.9%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 87.52 | 87.52 | 87.52 | 87.52 | 85.77 | ref | 0.71 | 25.60 | 38.46 | 38.46 | -12.65 ms (-93.4%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 87.95 | 87.95 | 87.95 | 87.95 | 86.20 | ref | 0.58 | 23.97 | 33.22 | 33.22 | -10.79 ms (-87.8%) |

## High-Res decode_to_width Wall (24x 1280×960 -> 320px HQ)

_Pure-CPU separable pre-filtered downscale + PSNR/SSIM fidelity vs Mitchell reference_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 20.62 | 20.72 | 20.71 | 20.71 | 20.71 | 1.06x | 259.79 | 278.79 | 414.80 | 414.80 | -88.94 ms (-34.7%) |
| FerroUI ProGPU.Rust (wgpu) | 20.78 | 20.78 | 20.84 | 20.84 | 20.84 | 1.06x | 224.04 | 237.06 | 382.61 | 382.61 | -74.74 ms (-32.7%) |
| FerroUI Skia Ganesh (Vulkan) | 22.05 | 22.05 | 21.25 | 15.32 | 15.32 | 1.13x | 34.68 | 44.08 | 91.17 | 91.17 | -21.41 ms (-49.2%) |
| FerroUI Skia (Raster CPU) | 10.67 | 10.67 | 10.67 | 10.67 | 10.67 | 0.55x | 34.08 | 36.16 | 75.76 | 75.76 | -17.44 ms (-45.6%) |
| FerroUI Vello Hybrid (wgpu) | 18.09 | 18.09 | 18.09 | 18.11 | 18.11 | 0.93x | 59.64 | 83.44 | 124.93 | 124.93 | -4.46 ms (-6.5%) |
| FerroUI Vello GPU (Compute) | 21.73 | 21.73 | 21.73 | 21.73 | 21.73 | 1.11x | 77.25 | 90.73 | 135.22 | 135.22 | -13.97 ms (-16.6%) |
| FerroUI Vello CPU | 18.08 | 18.08 | 18.08 | 18.08 | 18.08 | 0.93x | 47.33 | 51.53 | 106.22 | 106.22 | -20.21 ms (-36.9%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 19.52 | 19.52 | 19.52 | 19.52 | 19.52 | ref | 60.87 | 63.62 | 71.87 | 71.87 | -4.19 ms (-6.6%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 19.52 | 19.52 | 19.52 | 19.52 | 19.52 | ref | 60.35 | 65.53 | 69.94 | 69.94 | -2.34 ms (-3.7%) |

| Backend | Decode PSNR (dB) | Decode SSIM | Atlas Edge-Bleed Max Err | WriteableBitmap Refresh |
|---|---:|---:|---:|---|
| FerroUI ProGPU (C++ GPU) | 47.64 | 0.9957 | - | - |
| FerroUI ProGPU.Rust (wgpu) | 47.64 | 0.9957 | - | - |
| FerroUI Skia Ganesh (Vulkan) | 44.97 | 0.9874 | - | - |
| FerroUI Skia (Raster CPU) | 44.97 | 0.9874 | - | - |
| FerroUI Vello Hybrid (wgpu) | 51.33 | 0.9979 | - | - |
| FerroUI Vello GPU (Compute) | 51.33 | 0.9979 | - | - |
| FerroUI Vello CPU | 51.33 | 0.9979 | - | - |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 99.99 | 1.0000 | - | - |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 99.99 | 1.0000 | - | - |

## Rapid Scroll Burst + Idle Stop (40x 1024², 8 active)

_320 MiB raw fling burst; proves Small-queue scan resistance & 0-frame-lag drop retirement_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 77.93 | 73.94 | 66.03 | 47.41 | 47.41 | 0.38x | 1.79 | 16.70 | 23.78 | 23.78 | -1.96 ms (-35.7%) |
| FerroUI ProGPU.Rust (wgpu) | 76.83 | 76.83 | 64.92 | 46.31 | 46.37 | 0.38x | 1.71 | 23.54 | 25.99 | 25.99 | -0.97 ms (-37.4%) |
| FerroUI Skia Ganesh (Vulkan) | 85.71 | 85.71 | 57.71 | 31.10 | 31.10 | 0.42x | 16.27 | 19.58 | 20.51 | 20.51 | +11.41 ms (+419.5%) |
| FerroUI Skia (Raster CPU) | 44.35 | 44.35 | 44.35 | 36.47 | 36.47 | 0.22x | 15.28 | 15.85 | 16.20 | 16.20 | +6.46 ms (+73.8%) |
| FerroUI Vello Hybrid (wgpu) | 64.03 | 64.03 | 64.03 | 45.41 | 45.41 | 0.31x | 33.29 | 38.25 | 42.80 | 42.80 | +4.46 ms (+14.1%) |
| FerroUI Vello GPU (Compute) | 139.27 | 139.27 | 139.27 | 120.66 | 120.66 | 0.68x | 44.15 | 52.99 | 107.15 | 107.15 | -10.35 ms (-19.7%) |
| FerroUI Vello CPU | 76.40 | 76.40 | 76.40 | 76.40 | 28.42 | 0.37x | 13.09 | 16.55 | 21.98 | 21.98 | +4.46 ms (+43.7%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 204.36 | 204.36 | 204.36 | 204.36 | 120.48 | ref | 5.97 | 9.16 | 9.82 | 9.82 | -6.60 ms (-78.4%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 340.42 | 340.42 | 340.42 | 340.42 | 200.54 | ref | 8.87 | 11.63 | 24.30 | 24.30 | +2.64 ms (+30.1%) |

## Page Open/Close Lifecycle (4 cycles x 16x 512²)

_Repeated open/close sawtooth cycles — verifies deterministic GPU reclamation without monotonic drift_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 60.50 | 37.87 | 37.87 | 37.87 | 36.86 | 0.39x | 14.77 | 18.44 | 35.25 | 35.25 | -10.70 ms (-40.6%) |
| FerroUI ProGPU.Rust (wgpu) | 58.64 | 39.01 | 39.01 | 39.01 | 39.01 | 0.38x | 18.18 | 21.98 | 46.49 | 46.49 | -13.35 ms (-42.1%) |
| FerroUI Skia Ganesh (Vulkan) | 82.61 | 63.45 | 63.85 | 63.85 | 22.83 | 0.54x | 1.26 | 15.95 | 45.55 | 45.55 | -30.07 ms (-97.8%) |
| FerroUI Skia (Raster CPU) | 18.31 | 15.43 | 15.43 | 15.43 | 15.43 | 0.12x | 14.38 | 14.59 | 14.86 | 14.86 | -0.16 ms (-1.1%) |
| FerroUI Vello Hybrid (wgpu) | 74.38 | 51.62 | 51.62 | 51.62 | 51.62 | 0.48x | 32.94 | 60.98 | 72.99 | 72.99 | -25.84 ms (-48.3%) |
| FerroUI Vello GPU (Compute) | 82.00 | 60.12 | 60.12 | 60.12 | 60.12 | 0.53x | 48.34 | 67.07 | 83.66 | 83.66 | -24.45 ms (-36.0%) |
| FerroUI Vello CPU | 34.27 | 30.57 | 30.57 | 30.57 | 2.49 | 0.22x | 6.56 | 9.48 | 16.39 | 16.39 | -8.02 ms (-62.0%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 154.23 | 154.23 | 154.23 | 154.23 | 68.35 | ref | 13.86 | 16.90 | 19.66 | 19.66 | -9.63 ms (-54.4%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 154.23 | 154.23 | 154.23 | 154.23 | 68.36 | ref | 14.63 | 16.78 | 19.58 | 19.58 | -9.22 ms (-52.1%) |

## Visual Quality, ShelfAtlas Halo & WriteableBitmap Probe

_Verifies 0px ShelfAtlas bilinear edge-bleed and live WriteableBitmap texture refresh_

| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| FerroUI ProGPU (C++ GPU) | 14.56 | 14.56 | 14.56 | 14.55 | 14.55 | 3.53x | 99.15 | 99.15 | 99.15 | 99.15 | -10.02 ms (-10.1%) |
| FerroUI ProGPU.Rust (wgpu) | 15.24 | 15.24 | 15.24 | 15.22 | 15.26 | 3.69x | 142.43 | 142.43 | 142.43 | 142.43 | -15.03 ms (-10.5%) |
| FerroUI Skia Ganesh (Vulkan) | 30.26 | 30.26 | 30.26 | 26.72 | 26.72 | 7.33x | 105.77 | 105.77 | 105.77 | 105.77 | -39.87 ms (-37.7%) |
| FerroUI Skia (Raster CPU) | 4.83 | 4.83 | 4.83 | 4.83 | 4.83 | 1.17x | 63.04 | 63.04 | 63.04 | 63.04 | -0.41 ms (-0.7%) |
| FerroUI Vello Hybrid (wgpu) | 11.50 | 11.50 | 11.50 | 11.50 | 11.50 | 2.78x | 33.88 | 33.88 | 33.88 | 33.88 | -3.83 ms (-11.3%) |
| FerroUI Vello GPU (Compute) | 17.05 | 17.05 | 17.05 | 17.05 | 17.05 | 4.13x | 60.51 | 60.51 | 60.51 | 60.51 | -13.79 ms (-22.8%) |
| FerroUI Vello CPU | 11.78 | 11.78 | 11.78 | 11.80 | 11.80 | 2.85x | 31.17 | 31.17 | 31.17 | 31.17 | -6.21 ms (-19.9%) |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | 4.13 | 4.13 | 4.13 | 4.13 | 4.13 | ref | 5.02 | 5.02 | 5.02 | 5.02 | -0.74 ms (-14.8%) |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | 4.13 | 4.13 | 4.13 | 4.13 | 4.13 | ref | 4.49 | 4.49 | 4.49 | 4.49 | -0.44 ms (-9.9%) |

| Backend | Decode PSNR (dB) | Decode SSIM | Atlas Edge-Bleed Max Err | WriteableBitmap Refresh |
|---|---:|---:|---:|---|
| FerroUI ProGPU (C++ GPU) | - | - | 0/255 | PASS |
| FerroUI ProGPU.Rust (wgpu) | - | - | 0/255 | PASS |
| FerroUI Skia Ganesh (Vulkan) | - | - | 0/255 | PASS |
| FerroUI Skia (Raster CPU) | - | - | 0/255 | PASS |
| FerroUI Vello Hybrid (wgpu) | - | - | 0/255 | PASS |
| FerroUI Vello GPU (Compute) | - | - | 0/255 | PASS |
| FerroUI Vello CPU | - | - | 0/255 | PASS |
| GPUI Tuned (64 MiB LRU + 1024² Atlas) | - | - | 0/255 | PASS |
| GPUI Default (RetainAllImageCache + 1024² Atlas) | - | - | 0/255 | PASS |

