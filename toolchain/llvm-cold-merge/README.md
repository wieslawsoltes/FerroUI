# Profile-guided LLVM function merging

This experimental Linux x86-64 pass runs at the end of full LTO. It uses LLVM's
instrumentation profile and block frequencies to select cold functions for
parameterised merging. Functions with a hot entry, a hot block or missing
profile information remain outside both candidate sets. LLVM's exact merger
only sees the bodies created by the parameteriser.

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

Run the check from the repository root:

```bash
RUSTUP_TOOLCHAIN="$toolchain" python3 scripts/perf/global_merge_probe.py \
    --cold-plugin target/llvm-cold-merge/libFerroUIColdMerge.so
```

The probe builds a hot function and 32 cold variants with distinct call targets
and constant arguments. On the pinned nightly, the ordinary profiled build has
239,120 bytes of `.text`. With the plugin it has 231,712 bytes and one
parameterised body. All runs return the same result. An unprofiled run reports
that it has no instrumentation profile and leaves the module alone.

## Exercise a FerroUI application

Train the same application, target, toolchain and Cargo profile that will be
used for the measurement. Run a control build with the same profile data and
compare the first frame and the paths exercised by the training workload.

```bash
host=x86_64-unknown-linux-gnu
pgo=$(mktemp -d)
exe="target/$host/dist/hello-world"
llvm_profdata="$rust_sysroot/lib/rustlib/$host/bin/llvm-profdata"
plugin="$PWD/target/llvm-cold-merge/libFerroUIColdMerge.so"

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
    -Zllvm-plugins="$plugin" -Zverify-llvm-ir
```

The plugin reports how many functions the profile marked cold and how many it
protected. The HelloWorld training loop covers startup and drawing. The
plugin saved 533,056 `.text` bytes against a build using the same profile data.
Both executables captured pixel-identical frames. Performance on other
application paths depends on representative training and benchmarks.
[Linux measurements](../../docs/binary-size.md#parameterised-function-merging)
