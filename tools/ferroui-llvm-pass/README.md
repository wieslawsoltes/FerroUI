# FerroUI LLVM LTO Size-Optimization Pass Plugin

A C++17 LLVM New Pass Manager plugin (`libferroui_size_pass.{dylib,so}`) targeting Rust OOP generics bloat and metadata root retention in FerroUI whole-program LTO builds.

## Passes

1. **`ferroui-merge-similar`** (`FerroMergeSimilarFunctionsPass`)
   - Standard LLVM `MergeFunctions` only folds 100% bit-for-bit identical functions. In FerroUI, thousands of generic monomorphizations (`AnyValue::any_value_eq`, `StyledCodec`, `EffectiveValue<T>`, `ValueStore`, `ValueTypes::register_object`, `OnceLock::initialize`, `nullable_operation`, `FnOnce::call_once` shims) share identical CFG and instruction skeletons differing only in 1–8 constant operands (`TypeId` `i128` literals, `&'static TypeInfo`, vtable/property statics).
   - Factors differing constants into a shared `internal fastcc` core function (`__ferroui_merged_N`) and rewrites each duplicate into a minimal tail-call thunk.
   - Default mode (`-ferroui-merge-callees=false`) parameterizes only data constants and global pointers (zero new indirect calls). Optional second stage (`-ferroui-merge-callees=true`) also folds identical-ABI helper callees.

2. **`ferroui-oop-trim`** (`FerroOopRootTrimPass`)
   - Inspects the whole-program LTO call graph for runtime reflection consumers (`TypeInfo::markup`, `MarkupType::find_*`, `ValueTypes` untyped lookups) and `FerroPropertyRegistry::unregister_by_module`.
   - Nulls unreachable `TypeInfo::markup` / `TypeInfo::handle_registration` constant pointers, removes dead `MarkupType::register_used` calls, and empties dead `PropertyRoutes::route_unregister` / `StyledCodec::unregister` slots so LLVM's `GlobalDCE` cascades away unreachable metadata tables and closure adapters.

3. **`ferroui-size-pipeline`**
   - Runs `ferroui-oop-trim`, `globaldce`, `ferroui-merge-similar`, `globaldce`, `strip-dead-prototypes`.

## Building

```bash
cmake -S tools/ferroui-llvm-pass -B target/ferroui-llvm-pass \
  -DLLVM_DIR="$(brew --prefix llvm)/lib/cmake/llvm" \
  -DCMAKE_BUILD_TYPE=Release
cmake --build target/ferroui-llvm-pass -j
```

## Usage

### With stable Rust (recommended, version-independent via `scripts/ferroui-llvm-trim.py`)

```bash
python3 scripts/ferroui-llvm-trim.py \
  --plugin target/ferroui-llvm-pass/libferroui_size_pass.dylib \
  --two-stage --machine-outliner --oop-trim=auto \
  -- --profile dist -p hello-world --bin hello-world --no-default-features --features quartz
```

### Direct `rustc` plugin (when LLVM major version matches `rustc -vV`)

```bash
RUSTFLAGS="-Z llvm-plugins=$(pwd)/target/ferroui-llvm-pass/libferroui_size_pass.dylib" \
  cargo +nightly build --profile dist -p hello-world --bin hello-world
```
