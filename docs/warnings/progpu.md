# Known warnings: ProGPU crates

`ferroui-progpu` (`src/ProGPU/FerroUI.ProGPU`) and `ferroui-progpu-rust`
(`src/ProGPU/FerroUI.ProGPU.Rust`) build without compiler or Clippy warnings across all CI targets
(`macOS`, `iOS`, `Linux`, `Windows`, `Android`, and `wasm32-unknown-emscripten`), closing #2048
(part of #2052).

## Compiler warnings

On native desktop/mobile targets, all platform-specific paths (retained groups on macOS/iOS and tests, custom effect
prewarm on macOS/iOS/browser, and external texture import/raw handle helpers) are gated with exact
target `cfg` attributes. On `wasm32-unknown-emscripten`, native-only background QOI compaction helpers remain
unreferenced until gated:

| File:line | Lint | Builds | Why it is left | What a fix needs |
|---|---|---|---|---|
| `src/ProGPU/FerroUI.ProGPU/bitmap.rs:76` | `dead_code` (variant `CompressedQoi` is never constructed) | `wasm32-unknown-emscripten` | background QOI cold-bitmap compaction runs on native worker threads | gate `CompressedQoi` and its match arms with `#[cfg(not(target_family = "wasm"))]` |
| `src/ProGPU/FerroUI.ProGPU/bitmap.rs:87` | `dead_code` (field `width` is never read) | `wasm32-unknown-emscripten` | stored on cold bitmap backing for native QOI compaction | gate with `#[cfg(not(target_family = "wasm"))]` |
| `src/ProGPU/FerroUI.ProGPU/image_memory.rs:73` | `dead_code` (constant `QOI_END_MARKER` is never used) | `wasm32-unknown-emscripten` | used by `qoi_encode_if_smaller` on native compaction workers | gate with `#[cfg(not(target_family = "wasm"))]` |
| `src/ProGPU/FerroUI.ProGPU/image_memory.rs:89` | `dead_code` (function `qoi_encode_if_smaller` is never used) | `wasm32-unknown-emscripten` | QOI cold-bitmap encoder invoked by native compaction workers | gate with `#[cfg(not(target_family = "wasm"))]` |

## Clippy warnings

None known. `cargo clippy -p ferroui-progpu -p ferroui-progpu-rust --all-targets --no-deps -- -D warnings`
(including `ferroui-progpu --features text-quality-example` and browser
`wasm32-unknown-emscripten`) passes cleanly.
