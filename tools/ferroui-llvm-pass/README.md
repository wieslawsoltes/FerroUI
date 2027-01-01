# FerroUI LLVM LTO Size-Optimization Pass Plugin

A C++17 LLVM New Pass Manager plugin (`libferroui_size_pass.{dylib,so}`) targeting Rust OOP generics bloat and metadata root retention in FerroUI whole-program LTO builds.

## Passes

1. **`ferroui-merge-similar`** (`FerroMergeSimilarFunctionsPass`)
   - Standard LLVM `MergeFunctions` only folds 100% bit-for-bit identical functions. In FerroUI, thousands of generic monomorphizations (`AnyValue::any_value_eq`, `StyledCodec`, `EffectiveValue<T>`, `ValueStore`, `ValueTypes::register_object`, `OnceLock::initialize`, `nullable_operation`, `FnOnce::call_once` shims) share identical CFG and instruction skeletons differing only in 1–8 constant operands (`TypeId` `i128` literals, `&'static TypeInfo`, vtable/property statics).
   - Factors differing constants into a shared `internal fastcc` core function (`__ferroui_merged_N`) and rewrites each duplicate into a minimal tail-call thunk.
   - Default mode (`-ferroui-merge-callees=false`) parameterizes only data constants and global pointers (zero new indirect calls). Optional second stage (`-ferroui-merge-callees=true`) also folds identical-ABI helper callees.
   - Profile-guided gating (`-ferroui-pgo-hot-threshold=<N>`, default `1`): when `!prof !"function_entry_count"` metadata is present (from `-C profile-use`), skips merging functions with `entry_count >= threshold` so hot UI/layout/rendering paths pay zero thunk overhead while zero-count cold duplicates merge aggressively.

2. **`ferroui-oop-trim`** (`FerroOopRootTrimPass`)
   - Inspects the whole-program LTO call graph (using `llvm::demangle`, supporting both legacy and Rust `v0` symbol mangling) for runtime reflection consumers (`TypeInfo::markup`, `MarkupType::find_*`, `ValueTypes` untyped lookups) and `FerroPropertyRegistry::unregister_by_module`.
   - Nulls unreachable `TypeInfo::markup` / `TypeInfo::handle_registration` constant pointers in both `StaticType::TYPE` and `FERRO_OBJECT_TYPE` globals, removes dead `MarkupType::register_used` calls, and empties dead `PropertyRoutes::route_unregister` / `StyledCodec::unregister` slots so LLVM's `GlobalDCE` cascades away unreachable metadata tables and closure adapters.

3. **`ferroui-vfe-wpd`** (`FerroVfeWpdPass`, opt-in in pipeline via `-ferroui-enable-vfe-wpd=true`)
   - Whole-program FerroUI Virtual Function Elimination (VFE) and Whole-Program Devirtualization (WPD).
   - Tracks all local VTable globals and their slot byte offsets, elides calls whose target set consists exclusively of empty `ret void` no-ops, devirtualizes monomorphic single-target virtual calls directly, and nulls unread VTable slots so `GlobalDCE` strips dead virtual overrides.

4. **`ferroui-relative-vtables`** (`FerroRelativeVTablePass`, opt-in in pipeline via `-ferroui-relative-vtables=true`)
   - Lowers eligible non-escaping constant 64-bit pointer VTables into PC-relative 32-bit `i32` `.rodata` tables (matching C++ `-fexperimental-relative-c++-abi-vtables`), halving table footprint and eliminating `.rela.dyn` runtime relocations while preserving null slots.

5. **`ferroui-pgo-cold-opt`** (`FerroPgoColdOptPass`)
   - When PGO entry-count metadata is present (`-ferroui-pgo-cold-minsize=true`), marks local functions with `entry_count == 0` as `minsize` + `cold` and strips `inlinehint` while leaving executed functions and non-PGO modules untouched.

6. **`ferroui-emit-order`** (`FerroEmitOrderFilePass`)
   - When `-ferroui-emit-order-file=<path>` is given, emits all surviving non-declaration functions with `entry_count > 0` sorted by descending entry count using their exact post-pass `F.getName()` (with `-ferroui-order-prefix=auto` prepending `_` on Mach-O and empty string on ELF/COFF). Eliminates Rust `17h...E` symbol hash drift between PGO stages.

7. **`ferroui-size-pipeline`**
   - Runs `ferroui-oop-trim`, optional `ferroui-vfe-wpd`, `globaldce`, `ferroui-pgo-cold-opt`, `ferroui-merge-similar`, optional `ferroui-relative-vtables`, `globaldce`, `strip-dead-prototypes`, `ferroui-emit-order`.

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
  --pgo-profile target/pgo/full.profdata --order-file auto \
  -- --profile dist -p hello-world --bin hello-world --no-default-features --features quartz
```

### Pass verification test

```bash
python3 tools/ferroui-llvm-pass/test_pgo_pass.py \
  --plugin target/ferroui-llvm-pass/libferroui_size_pass.dylib \
  --opt "$(brew --prefix llvm)/bin/opt"
```

### Direct `rustc` plugin (when LLVM major version matches `rustc -vV`)

```bash
RUSTFLAGS="-Z llvm-plugins=$(pwd)/target/ferroui-llvm-pass/libferroui_size_pass.dylib" \
  cargo +nightly build --profile dist -p hello-world --bin hello-world
```
