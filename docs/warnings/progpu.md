# Known warnings: ProGPU crates

`ferroui-progpu` (`src/ProGPU/FerroUI.ProGPU`) and `ferroui-progpu-rust`
(`src/ProGPU/FerroUI.ProGPU.Rust`) build without compiler or Clippy warnings across all CI targets
(`macOS`, `iOS`, `Linux`, `Windows`, `Android`, and `wasm32-unknown-emscripten`), closing #2048
(part of #2052).

## Compiler warnings

None known. All platform-specific paths (retained groups on macOS/iOS and tests, custom effect
prewarm on macOS/iOS/browser, and external texture import/raw handle helpers) are gated with exact
target `cfg` attributes rather than blanket `allow` attributes, validated against the Skia pixel
parity suite, desktop Metal Cranpose frame/startup benchmarks, and browser WebGPU benchmarks.

## Clippy warnings

None known. `cargo clippy -p ferroui-progpu -p ferroui-progpu-rust --all-targets --no-deps -- -D warnings`
(including `ferroui-progpu --features text-quality-example` and browser
`wasm32-unknown-emscripten`) passes cleanly.
