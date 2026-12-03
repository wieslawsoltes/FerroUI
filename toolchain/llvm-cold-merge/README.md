# Profile-guided LLVM size optimisation

These experimental Linux x86-64 plugins use LLVM instrumentation profiles and
block frequencies to select functions with cold entries and cold blocks.
`FerroUIProfileSize` adds LLVM's size optimisation attributes before full-LTO
inlining. `FerroUIColdMerge` parameterises eligible cold functions at the end
of full LTO and shares the identical bodies created by the parameteriser.

## Build against the pinned nightly

Use Rust `nightly-2026-12-03` and LLVM revision
`08ec928a5bd1866f4008c8ad216166ca685fd380` from `rust-lang/llvm-project`.
The shared library comes from that Rust toolchain. The LLVM checkout supplies
the headers and TableGen definitions, including the sibling `cmake`,
`third-party` and `libc` directories. This builds the generated headers and the
plugin. The plugin links to the compiler's existing LLVM library.

```bash
toolchain=nightly-2026-12-03
rustup toolchain install "$toolchain" --profile minimal --component llvm-tools

llvm_checkout=/path/to/rust-lang/llvm-project
llvm_headers="$PWD/target/cold-merge-llvm-headers"
cmake -S "$llvm_checkout/llvm" -B "$llvm_headers" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release -DLLVM_TARGETS_TO_BUILD=X86 -DLLVM_BUILD_TOOLS=OFF \
    -DLLVM_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_INCLUDE_BENCHMARKS=OFF \
    -DLLVM_INCLUDE_DOCS=OFF -DLLVM_ENABLE_TERMINFO=OFF -DLLVM_ENABLE_ZLIB=OFF \
    -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_Z3_SOLVER=OFF
cmake --build "$llvm_headers" --target intrinsics_gen analysis_gen vt_gen

rust_sysroot=$(rustc +"$toolchain" --print sysroot)
cmake -S toolchain/llvm-cold-merge -B target/llvm-cold-merge -G Ninja \
    -DCMAKE_BUILD_TYPE=Release -DLLVM_SOURCE_DIR="$llvm_checkout/llvm" \
    -DLLVM_GENERATED_DIR="$llvm_headers" \
    -DRUST_LLVM_LIBRARY="$rust_sysroot/lib/libLLVM.so.23.1-rust-1.102.0-nightly"
cmake --build target/llvm-cold-merge
```

Verify the plugins with the probe from the repository root.

```bash
RUSTUP_TOOLCHAIN="$toolchain" python3 scripts/perf/global_merge_probe.py \
    --cold-plugin target/llvm-cold-merge/libFerroUIColdMerge.so
RUSTUP_TOOLCHAIN="$toolchain" python3 scripts/perf/global_merge_probe.py \
    --cold-plugin target/llvm-cold-merge/libFerroUIProfileSize.so
```

The probe builds a hot function and 32 cold variants with distinct call targets
and constant arguments. On the pinned nightly, the ordinary profiled build has
239,120 bytes of `.text`. With `FerroUIColdMerge` it has 231,712 bytes and one
parameterised body. With `FerroUIProfileSize` it has 238,352 bytes. All runs
return the same result. The passes need an instrumentation profile to select
candidates.

## Exercise a FerroUI application

Train the same application, target, toolchain and Cargo profile that will be
used for the measurement. Run a control build with the same profile data and
compare the first frame and the paths exercised by the training workload.

```bash
host=x86_64-unknown-linux-gnu
pgo=$(mktemp -d)
exe="target/$host/dist/hello-world"
llvm_profdata="$rust_sysroot/lib/rustlib/$host/bin/llvm-profdata"
merge_plugin="$PWD/target/llvm-cold-merge/libFerroUIColdMerge.so"
size_plugin="$PWD/target/llvm-cold-merge/libFerroUIProfileSize.so"
plugins="$merge_plugin"

RUSTFLAGS="-Cprofile-generate=$pgo" cargo +"$toolchain" build \
    --locked --target "$host" --profile dist -p hello-world
for launch in 1 2 3; do
    xvfb-run -a env LLVM_PROFILE_FILE="$pgo/train-%p.profraw" \
        FERROUI_SMOKE_EXIT_MS=1500 "$exe"
done
"$llvm_profdata" merge -o "$pgo/hello.profdata" "$pgo"/train-*.profraw

export RUSTFLAGS="-Cprofile-use=$pgo/hello.profdata -Cllvm-args=-pgso=true"
cargo +"$toolchain" build --locked --target "$host" --profile dist -p hello-world
cp "$exe" "$pgo/hello-world-pgso"
cargo +"$toolchain" rustc --locked --target "$host" --profile dist -p hello-world --bin hello-world -- \
    -Zllvm-plugins="$plugins" -Zverify-llvm-ir
```

Set `plugins="$size_plugin"` to measure the early pass or
`plugins="$size_plugin $merge_plugin"` to measure both. The HelloWorld training
loop covers startup and drawing. Separately, `FerroUIColdMerge` and
`FerroUIProfileSize` saved 533,056 and 472,464 `.text` bytes against the same
profiled build. Together they saved 962,832 `.text` bytes. Their executables
captured pixel-identical frames. The two-pass build took 14–16% longer to draw
its first frame in repeated comparisons. Performance on other application
paths depends on representative training and benchmarks.
[Linux measurements](../../docs/binary-size.md#parameterised-function-merging)
