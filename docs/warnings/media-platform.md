# Known warnings: media, camera, video and remaining platform crates

Part of the warning-free builds epic (#2052), ticket #2054. These warnings are left in the code on
purpose: a fix would change code on a frame or render path of the media crates, so it needs a run of
the local performance gate first. The code is unchanged and carries no `allow` for them.

| File:line | Lint | Builds | Why a fix could affect performance | What a fix needs |
|---|---|---|---|---|
| `src/FerroUI.Media.OpenGL/renderer.rs:91` | `deprecated` (`AtomicU64::fetch_update`, renamed `try_update`) | every build of `ferroui-media-opengl` with a current toolchain | `GlTextureRenderer::render` takes the sequence of every frame the OpenGL texture renderer produces; `try_update` also needs a newer Rust than the workspace baseline (1.89) | move to `try_update` when the baseline allows it, or to a `compare_exchange` loop, with a gate run of the media frame benchmarks |
| `src/FerroUI.Media.Metal/lib.rs:167` | `deprecated` (`AtomicU64::fetch_update`, renamed `try_update`) | Apple builds of `ferroui-media-metal` with a current toolchain | the same sequence counter in the `render` of the Metal texture renderer, once per frame; `try_update` needs a newer Rust than the baseline (1.89) | the same change as the OpenGL renderer, with a gate run of the media frame benchmarks on Metal |
