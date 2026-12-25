# FerroUI + ProGPU Gaming HUD Stress Benchmark (`ferroui-gaming-hud-bench`)

Standardized AAA 4K60 (16.67 ms), 4K120 (8.33 ms), and 1080p120 Windows Handheld HUD workload (Issue #1731, Epic E2.4):

- Rotating tactical minimap + 24 objective/squad blips
- 64 floating enemy health bars + animated damage tags
- Animated 8-wedge radial weapon wheel
- Blurred 200-slot inventory modal grid
- 60-line live killfeed / combat log
- 120-sample real-time telemetry sparkline
- HDR scRGB (`paper_white_nits = 240`), AMD FSR 4.1.2 / Frame-Gen HUD-less dirty tracking, and triple-buffered zero-alloc upload ring arena

## Usage

```bash
cargo run --release --manifest-path benchmarks/gaming-hud-bench/Cargo.toml -- --4k120 --frames 240
cargo run --release --manifest-path benchmarks/gaming-hud-bench/Cargo.toml -- --4k60 --frames 240
cargo run --release --manifest-path benchmarks/gaming-hud-bench/Cargo.toml -- --handheld --frames 240
cargo test --manifest-path benchmarks/gaming-hud-bench/Cargo.toml
```
